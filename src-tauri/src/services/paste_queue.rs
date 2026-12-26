use crate::app_state::{AppDataDir, PasteQueue, PasteQueueState, SessionHistory, SettingsState};
use crate::database::DbState;
use crate::error::AppResult;
use crate::infrastructure::repository::clipboard_repo::ClipboardRepository;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    id: i64,
    target: usize,
    generation: u64,
}

impl PasteQueueState {
    fn cancel_requests(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.targets.clear();
    }

    fn replace(&mut self, ids: Vec<i64>) {
        self.cancel_requests();
        self.items = ids.into();
    }

    // One request per physical press. The first starts a single consumer;
    // further presses are counted even while a large image is being decoded.
    fn request(&mut self, target: usize) -> bool {
        if target == 0 || self.targets.len() >= self.items.len() {
            return false;
        }
        self.targets.push_back(target);
        !std::mem::replace(&mut self.running, true)
    }

    fn next(&self) -> Option<Step> {
        Some(Step {
            id: *self.items.front()?,
            target: *self.targets.front()?,
            generation: self.generation,
        })
    }

    fn commit(&mut self, step: Step) -> bool {
        if self.next() != Some(step) { return false; }
        self.items.pop_front();
        self.targets.pop_front();
        true
    }

    fn skip_missing(&mut self, step: Step) {
        if self.next() != Some(step) { return; }
        self.items.retain(|id| *id != step.id);
        self.targets.truncate(self.items.len());
    }
}

#[tauri::command]
pub fn get_paste_queue(state: State<'_, PasteQueue>) -> Vec<i64> {
    state.0.lock().unwrap().items.iter().copied().collect()
}

fn notify(app: &AppHandle) {
    let ids = get_paste_queue(app.state::<PasteQueue>());
    let _ = app.emit("paste-queue-changed", &ids);
    if ids.is_empty() {
        let _ = app.emit("queue-finished", ());
    }
}

#[tauri::command]
pub fn set_paste_queue(app_handle: AppHandle, state: State<'_, PasteQueue>, item_ids: Vec<i64>) -> AppResult<()> {
    state.0.lock().unwrap().replace(item_ids);
    notify(&app_handle);
    Ok(())
}

pub fn clear(app: &AppHandle) {
    app.state::<PasteQueue>().0.lock().unwrap().replace(Vec::new());
    notify(app);
}

pub fn append(app: &AppHandle, id: i64) {
    let state = app.state::<PasteQueue>();
    {
        let mut queue = state.0.lock().unwrap();
        if id == 0 || !app.state::<SettingsState>().sequential_mode.load(Ordering::Relaxed) { return; }
        // History deduplication may share an id between several distinct copies.
        queue.items.push_back(id);
    }
    notify(app);
}

pub fn remap(app: &AppHandle, old: i64, new: i64) {
    let state = app.state::<PasteQueue>();
    {
        let mut queue = state.0.lock().unwrap();
        if old == new || !queue.items.contains(&old) { return; }
        if queue.items.front() == Some(&old) { queue.cancel_requests(); }
        if new == 0 {
            queue.items.retain(|id| *id != old);
            let remaining = queue.items.len();
            queue.targets.truncate(remaining);
        } else {
            for id in &mut queue.items {
                if *id == old { *id = new; }
            }
        }
    }
    notify(app);
}

pub fn remove(app: &AppHandle, id: i64) {
    remap(app, id, 0);
}

// Bulk deletion can leave pinned or tagged entries in history. Prune only
// missing ids, keeping the order and multiplicity of everything still valid.
pub fn prune(app: &AppHandle) {
    let ids = get_paste_queue(app.state::<PasteQueue>());
    if ids.is_empty() { return; }
    let db = app.state::<DbState>();
    let session = app.state::<SessionHistory>();
    let mut missing = std::collections::HashSet::new();
    {
        let conn = db.conn.lock().unwrap();
        let entries = session.0.lock().unwrap();
        for id in ids {
            let exists = if id < 0 {
                entries.iter().any(|item| item.id == id)
            } else {
                conn.query_row("SELECT EXISTS(SELECT 1 FROM clipboard_history WHERE id=?)",
                    [id], |row| row.get::<_, bool>(0)).unwrap_or(true)
            };
            if !exists { missing.insert(id); }
        }
    }
    if !missing.is_empty() {
        let state = app.state::<PasteQueue>();
        let mut queue = state.0.lock().unwrap();
        queue.cancel_requests();
        queue.items.retain(|id| !missing.contains(id));
        drop(queue);
        notify(app);
    }
}

fn foreground() -> usize {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as usize }
}

#[tauri::command]
pub fn paste_next_step(app_handle: AppHandle) {
    if !app_handle.state::<SettingsState>().sequential_mode.load(Ordering::Relaxed) { return; }
    let start = app_handle.state::<PasteQueue>().0.lock().unwrap().request(foreground());
    if start {
        tauri::async_runtime::spawn(async move { drain(&app_handle).await });
    }
}

fn can_paste(app: &AppHandle, step: Step) -> bool {
    app.state::<SettingsState>().sequential_mode.load(Ordering::Relaxed)
        && !crate::app::window_manager::is_lightweight(app)
        && !crate::app::commands::hotkey_cmd::hotkeys_suppressed()
        && foreground() == step.target
        && app.state::<PasteQueue>().0.lock().unwrap().next() == Some(step)
}

fn cancel(app: &AppHandle, step: Step, failed: bool) {
    let state = app.state::<PasteQueue>();
    let mut queue = state.0.lock().unwrap();
    if queue.next() == Some(step) {
        queue.cancel_requests();
        drop(queue);
        if failed { let _ = app.emit("paste-queue-error", ()); }
    }
}

async fn drain(app: &AppHandle) {
    let state = app.state::<PasteQueue>();
    let db = app.state::<DbState>();
    let session = app.state::<SessionHistory>();
    let settings = app.state::<SettingsState>();
    loop {
        let step = {
            let mut queue = state.0.lock().unwrap();
            let Some(step) = queue.next() else {
                queue.running = false;
                return;
            };
            step
        };

        // Release the queue lock before any session/DB work or clipboard I/O.
        let payload = if step.id < 0 {
            let entries = session.0.lock().unwrap();
            entries.iter().find(|e| e.id == step.id)
                .map(|e| (e.content.clone(), e.content_type.clone(), e.html_content.clone()))
        } else {
            match db.repo.get_entry_content_with_html(step.id) {
                Ok(entry) => entry,
                Err(_) => { cancel(app, step, true); continue; }
            }
        };
        let Some((content, kind, html)) = payload else {
            state.0.lock().unwrap().skip_missing(step);
            notify(app);
            continue;
        };
        if !can_paste(app, step) { cancel(app, step, false); continue; }
        if crate::services::clipboard_ops::prepare_clipboard_payload(
            &content, &kind, html.as_deref(), kind == "rich_text" && html.is_some(),
        ).await.is_err() {
            cancel(app, step, true);
            continue;
        }
        // The user may have changed window, cleared the queue or disabled
        // sequential paste while the clipboard was being prepared.
        if !can_paste(app, step) { cancel(app, step, false); continue; }
        let method = settings.paste_method.lock().unwrap().clone();
        crate::services::clipboard_ops::send_paste_keystroke(&method, Some(&content), Some(&kind));
        restore_held_alt();
        // Allow the recipient to read the current clipboard before the next step.
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;

        let last_copy = {
            let mut queue = state.0.lock().unwrap();
            if !queue.commit(step) { continue; }
            !queue.items.contains(&step.id)
        };
        notify(app);
        let _ = app.emit("queue-item-pasted", step.id);

        if settings.delete_after_paste.load(Ordering::Relaxed) && last_copy {
            {
                let mut entries = session.0.lock().unwrap();
                entries.retain(|e| e.id != step.id);
                session.forget_ocr(step.id);
            }
            let deleted = step.id < 0 || {
                let dir = app.state::<AppDataDir>().0.lock().unwrap().clone();
                db.repo.delete(step.id, Some(&dir)).is_ok()
            };
            if deleted { let _ = app.emit("clipboard-removed", step.id); }
        } else if step.id > 0 {
            let _ = db.repo.increment_use_count(step.id);
        }
    }
}

// The shared paste routine releases modifiers. Restore Alt for repeated V
// presses only if the user has not released it during that operation.
fn restore_held_alt() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_MENU, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    };
    if !crate::app::hooks::PHYSICAL_ALT.load(Ordering::Relaxed) { return; }
    let alt = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, ..Default::default() } },
    };
    unsafe { SendInput(&[alt], std::mem::size_of::<INPUT>() as i32); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_presses_start_one_consumer_and_preserve_copy_order() {
        let mut queue = PasteQueueState::default();
        queue.replace(vec![9, -1, 9]);
        assert!(queue.request(5));
        assert!(!queue.request(5));
        assert!(!queue.request(5));
        assert!(!queue.request(5)); // no extra paste reserved for a future copy
        assert_eq!(queue.targets.len(), 3);
        for id in [9, -1, 9] {
            let step = queue.next().unwrap();
            assert_eq!(step.id, id);
            assert!(queue.commit(step));
        }
        assert!(queue.items.is_empty());
        queue.items.push_back(7);
        assert_eq!(queue.next(), None);
    }

    #[test]
    fn copying_during_paste_appends_and_failure_preserves_head() {
        let mut queue = PasteQueueState::default();
        queue.replace(vec![1, 2]);
        queue.request(1);
        let first = queue.next().unwrap();
        queue.items.push_back(3);
        assert!(queue.commit(first));
        queue.request(2);
        let stale = queue.next().unwrap();
        queue.cancel_requests();
        assert_eq!(queue.items, [2, 3]);
        queue.request(2);
        assert!(!queue.commit(stale));
        assert_eq!(queue.next().unwrap().id, 2);
    }

    #[test]
    fn clear_then_recopy_cancels_pending_presses_even_for_reused_id() {
        let mut queue = PasteQueueState::default();
        queue.replace(vec![8, 8]);
        queue.request(42);
        queue.request(42);
        let old = queue.next().unwrap();
        queue.replace(vec![]);
        queue.items.push_back(8);
        assert_eq!(queue.next(), None);
        queue.request(42);
        assert!(!queue.commit(old));
        assert_eq!(queue.items, [8]);
    }

    #[test]
    fn missing_items_do_not_use_up_a_paste_request() {
        let mut queue = PasteQueueState::default();
        queue.replace(vec![-4, -4, 6]);
        assert!(!queue.request(0));
        assert!(queue.request(7));
        queue.skip_missing(queue.next().unwrap());
        let step = queue.next().unwrap();
        assert_eq!((step.id, step.target), (6, 7));
        assert!(queue.commit(step));
        assert_eq!(queue.next(), None);
        assert!(!queue.request(7));
    }
}
