use crate::app_state::{AppDataDir, PasteQueue, PasteQueueState, SessionHistory, SettingsState};
use crate::database::DbState;
use crate::error::AppResult;
use crate::infrastructure::repository::clipboard_repo::ClipboardRepository;
use crate::infrastructure::windows_api::window_tracker::is_valid_paste_target;
use crate::services::clipboard_ops;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_INSERT, VK_LCONTROL,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_V,
};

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
        self.last_press = Some(std::time::Instant::now());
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

#[tauri::command]
pub async fn append_paste_queue(app_handle: AppHandle, item_ids: Vec<i64>) -> Result<(), String> {
    let ids = super::clipboard_batch::selection_ids(item_ids)?;
    let db = app_handle.state::<DbState>();
    let session = app_handle.state::<SessionHistory>();
    let state = app_handle.state::<PasteQueue>();
    let settings = app_handle.state::<SettingsState>();
    {
        // Follow prune's DB -> session lock order. Don't let a deletion slip
        // between the existence check and append. No image bytes are loaded.
        let conn = db.conn.lock().map_err(|_| "BATCH_READ_FAILED")?;
        let entries = session.0.lock().map_err(|_| "BATCH_READ_FAILED")?;
        let mut lookup = conn.prepare_cached("SELECT EXISTS(SELECT 1 FROM clipboard_history WHERE id=?)")
            .map_err(|_| "BATCH_READ_FAILED")?;
        for &id in &ids {
            let exists = if id < 0 {
                entries.iter().any(|entry| entry.id == id)
            } else {
                lookup.query_row([id], |row| row.get::<_, bool>(0)).map_err(|_| "BATCH_READ_FAILED")?
            };
            if !exists { return Err("BATCH_MISSING".into()); }
        }
        let mut queue = state.0.lock().map_err(|_| "BATCH_READ_FAILED")?;
        if !settings.sequential_mode.load(Ordering::Relaxed) {
            return Err("QUEUE_DISABLED".into());
        }
        // Only append. Replacing the queue would cancel pending hotkey presses.
        queue.items.extend(ids);
    }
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
    let target = foreground();
    // A hotkey in our own search field or on a shell overlay must not
    // consume a step or paste into a previously active, unrelated app.
    if !is_valid_paste_target(target) { return; }
    let start = app_handle.state::<PasteQueue>().0.lock().unwrap().request(target);
    if start {
        tauri::async_runtime::spawn(async move { drain(&app_handle).await });
    }
}

fn can_paste(app: &AppHandle, step: Step) -> bool {
    app.state::<SettingsState>().sequential_mode.load(Ordering::Relaxed)
        && !crate::app::window_manager::is_lightweight(app)
        && !crate::app::commands::hotkey_cmd::hotkeys_suppressed()
        && is_valid_paste_target(step.target)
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

// A physical Alt-up can arrive between sampling Alt and restoring it in
// SendInput. Keep counting presses, but let a burst finish before injecting.
fn shortcut_busy(app: &AppHandle) -> bool {
    let last = app.state::<PasteQueue>().0.lock().unwrap().last_press;
    last.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(48))
        || MODIFIERS.iter().chain([VK_V].iter()).any(|key| unsafe {
            GetAsyncKeyState(key.0 as i32) < 0
        })
}

async fn wait_for_release(app: &AppHandle, step: Step) -> bool {
    let start = std::time::Instant::now();
    while shortcut_busy(app) {
        if !can_paste(app, step) || start.elapsed().as_secs() >= 10 { return false; }
        tokio::time::sleep(std::time::Duration::from_millis(8)).await;
    }
    can_paste(app, step)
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
        if !wait_for_release(app, step).await { cancel(app, step, false); continue; }
        if clipboard_ops::prepare_clipboard_payload(
            &content, &kind, html.as_deref(), kind == "rich_text" && html.is_some(),
        ).await.is_err() {
            cancel(app, step, true);
            continue;
        }
        // The user may have changed window, cleared the queue or disabled
        // sequential paste while the clipboard was being prepared.
        let method = settings.paste_method.lock().unwrap().clone();
        let (sequence, own) = clipboard_ops::clipboard_sequences();
        let valid = || can_paste(app, step)
            && own == Some(sequence)
            && crate::infrastructure::windows_api::win_clipboard::get_clipboard_sequence_number() == sequence;
        if shortcut_busy(app) && !wait_for_release(app, step).await {
            cancel(app, step, false);
            continue;
        }
        let sent = if method == "game_mode" && matches!(kind.as_str(), "text" | "code" | "url" | "rich_text") {
            clipboard_ops::send_queued_game_text(&content, &valid)
        } else {
            let ctrl_v = method != "shift_insert" || matches!(kind.as_str(), "image" | "video");
            send_paste_batch(ctrl_v, valid)
        };
        if !sent {
            cancel(app, step, true);
            continue;
        }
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

const MODIFIERS: [VIRTUAL_KEY; 8] = [
    VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT,
];

fn key_event(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut ki = KEYBDINPUT { wVk: key, ..Default::default() };
    if up { ki.dwFlags |= KEYEVENTF_KEYUP; }
    if matches!(key, VK_INSERT | VK_RCONTROL | VK_RMENU | VK_LWIN | VK_RWIN) {
        ki.dwFlags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

// Send the whole chord in one batch. Between separate modifier-up and
// modifier-down calls a rapid second Alt+V could otherwise become plain V.
fn paste_batch(ctrl_v: bool, down: impl Fn(VIRTUAL_KEY) -> bool) -> Vec<INPUT> {
    let (needed, key) = if ctrl_v {
        ([VK_LCONTROL, VK_RCONTROL], VK_V)
    } else {
        ([VK_LSHIFT, VK_RSHIFT], VK_INSERT)
    };
    let mut keys = Vec::with_capacity(10);
    let mut held = false;
    for modifier in MODIFIERS {
        if !down(modifier) { continue; }
        if needed.contains(&modifier) { held = true; }
        else { keys.push((modifier, true)); }
    }
    if !held { keys.push((needed[0], false)); }
    keys.push((key, false));
    keys.iter().map(|&(k, up)| key_event(k, up))
        .chain(keys.iter().rev().map(|&(k, up)| key_event(k, !up)))
        .collect()
}

fn dispatch_batch(inputs: &[INPUT], valid: impl FnOnce() -> bool, mut send: impl FnMut(&[INPUT]) -> usize) -> bool {
    if !valid() { return false; }
    let sent = send(inputs);
    if sent == inputs.len() { return true; }
    // The second half exactly undoes the first in reverse order. If only a
    // prefix was accepted, balance just those keys without retrying the paste.
    let unbalanced = sent.min(inputs.len().saturating_sub(sent));
    if unbalanced > 0 { send(&inputs[inputs.len() - unbalanced..]); }
    false
}

fn send_paste_batch(ctrl_v: bool, valid: impl FnOnce() -> bool) -> bool {
    let inputs = paste_batch(ctrl_v, |key| unsafe { GetAsyncKeyState(key.0 as i32) < 0 });
    dispatch_batch(&inputs, valid, |batch| unsafe {
        SendInput(batch, std::mem::size_of::<INPUT>() as i32) as usize
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strokes(inputs: &[INPUT]) -> Vec<(VIRTUAL_KEY, bool)> {
        inputs.iter().map(|input| {
            let key = unsafe { input.Anonymous.ki };
            (key.wVk, key.dwFlags.contains(KEYEVENTF_KEYUP))
        }).collect()
    }

    #[test]
    fn queue_shortcuts_restore_only_held_keys_in_one_batch() {
        let inputs = paste_batch(true, |k| k == VK_LMENU);
        assert_eq!(strokes(&inputs), [
            (VK_LMENU, true), (VK_LCONTROL, false), (VK_V, false),
            (VK_V, true), (VK_LCONTROL, true), (VK_LMENU, false),
        ]);
        let inputs = paste_batch(false, |k| matches!(k, VK_RSHIFT | VK_LMENU));
        assert_eq!(strokes(&inputs), [
            (VK_LMENU, true), (VK_INSERT, false), (VK_INSERT, true), (VK_LMENU, false),
        ]);
        assert!(unsafe { inputs[1].Anonymous.ki.dwFlags.contains(KEYEVENTF_EXTENDEDKEY) });
        let inputs = paste_batch(true, |k| matches!(k, VK_RCONTROL | VK_RMENU));
        assert_eq!(strokes(&inputs), [
            (VK_RMENU, true), (VK_V, false), (VK_V, true), (VK_RMENU, false),
        ]);
        assert!(dispatch_batch(&inputs, || true, |batch| {
            assert_eq!(batch.len(), 4);
            batch.len()
        }));
    }

    #[test]
    fn queue_does_not_send_to_a_stale_target_or_accept_partial_input() {
        let inputs = paste_batch(true, |k| matches!(k, VK_LSHIFT | VK_LMENU));
        assert!(!dispatch_batch(&inputs, || false, |_| panic!("target changed")));
        for accepted in 0..inputs.len() {
            let mut calls = 0;
            assert!(!dispatch_batch(&inputs, || true, |batch| {
                calls += 1;
                if calls == 1 { return accepted; }
                let cleanup = strokes(batch);
                assert!(!cleanup.contains(&(VK_V, false)));
                assert_eq!(cleanup.len(), accepted.min(inputs.len() - accepted));
                batch.len()
            }));
            assert_eq!(calls, if accepted == 0 { 1 } else { 2 });
        }
    }

    #[test]
    fn rapid_presses_start_one_consumer_and_preserve_copy_order() {
        let mut queue = PasteQueueState::default();
        queue.replace(vec![9, -1, 9]);
        assert!(queue.request(5));
        assert!(queue.last_press.is_some());
        queue.last_press = None;
        assert!(!queue.request(5));
        assert!(queue.last_press.is_some(), "a queued press must renew the quiet period");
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
