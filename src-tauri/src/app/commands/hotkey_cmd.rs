use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use crate::app_state::SettingsState;
use crate::error::{AppResult, AppError};
use crate::global_state::{GLOBAL_APP_HANDLE, HOTKEY_STRING};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

use crate::app::setup::normalize_shortcut_string;
use crate::app::hooks::is_win_v_hotkey;
use crate::infrastructure::windows_api::window_tracker::foreground_is_fullscreen;

static DISABLE_HOTKEYS_FULLSCREEN: AtomicBool = AtomicBool::new(false);
static HOTKEYS_SUSPENDED: AtomicBool = AtomicBool::new(false);

pub(crate) fn hotkeys_suppressed() -> bool {
    DISABLE_HOTKEYS_FULLSCREEN.load(Ordering::Relaxed) && foreground_is_fullscreen()
}

pub(crate) fn set_fullscreen_policy(enabled: bool) {
    DISABLE_HOTKEYS_FULLSCREEN.store(enabled, Ordering::Relaxed);
}

fn should_register(hotkey: &str, main: bool, suspended: bool) -> bool {
    if hotkey.is_empty() || hotkey.eq_ignore_ascii_case("MouseMiddle")
        || hotkey.eq_ignore_ascii_case("MButton")
    {
        return false;
    }
    // The main Win+V shortcut has its own low-level hook. If the user
    // assigned Win+V to another action, keep that registration instead.
    if is_win_v_hotkey(hotkey) { !main } else { !suspended }
}

fn same_shortcut(value: &str, key: Shortcut) -> bool {
    if is_win_v_hotkey(value) {
        return key == Shortcut::new(Some(Modifiers::SUPER), Code::KeyV);
    }
    normalize_shortcut_string(value).parse::<Shortcut>().ok() == Some(key)
}

fn parse_sequential(value: &str, other_keys: [&str; 3]) -> AppResult<Shortcut> {
    let key = normalize_shortcut_string(value).parse::<Shortcut>()
        .map_err(|_| AppError::Validation("请设置有效的连续粘贴快捷键".into()))?;
    // Ctrl+V and Shift+Insert are also emitted by the paste pipeline.
    if (key.mods == Modifiers::CONTROL && matches!(key.key, Code::KeyC | Code::KeyV | Code::KeyF | Code::Insert))
        || (key.mods == Modifiers::SHIFT && key.key == Code::Insert)
    {
        return Err(AppError::Validation("不能占用复制、粘贴或搜索快捷键".into()));
    }
    if other_keys.iter().any(|other| same_shortcut(other, key)) {
        return Err(AppError::Validation("连续粘贴与主窗口、搜索或富文本粘贴快捷键冲突".into()));
    }
    Ok(key)
}

fn validate_sequential(settings: &SettingsState, value: &str) -> AppResult<Shortcut> {
    let main = settings.main_hotkey.lock().unwrap().clone();
    let search = settings.search_hotkey.lock().unwrap().clone();
    let rich = settings.rich_paste_hotkey.lock().unwrap().clone();
    parse_sequential(value, [&main, &search, &rich])
}

pub(crate) fn sequential_shortcut(settings: &SettingsState) -> AppResult<Shortcut> {
    let value = settings.sequential_paste_hotkey.lock().unwrap().clone();
    validate_sequential(settings, &value)
}

pub(super) fn check_sequential_conflict(settings: &SettingsState, value: &str) -> AppResult<()> {
    if settings.sequential_mode.load(Ordering::Relaxed) {
        let current = settings.sequential_paste_hotkey.lock().unwrap().clone();
        let preferred = settings.preferred_sequential_hotkey.lock().unwrap().clone();
        if [current, preferred].iter().any(|s| normalize_shortcut_string(s)
            .parse::<Shortcut>().is_ok_and(|key| same_shortcut(value, key))) {
            return Err(AppError::Validation("该快捷键已用于连续粘贴".into()));
        }
    }
    Ok(())
}

fn binding_error(error: tauri_plugin_global_shortcut::Error) -> AppError {
    // The plugin erases global-hotkey's AlreadyRegistered variant into a string.
    // Only this specific OS conflict is recoverable by trying another shortcut.
    match error {
        tauri_plugin_global_shortcut::Error::GlobalHotkey(message)
            if message.starts_with("HotKey already registered:") => AppError::ShortcutInUse,
        other => AppError::Internal(format!("连续粘贴快捷键注册失败: {other}")),
    }
}

fn set_binding(app: &AppHandle, key: Shortcut, register: bool) -> AppResult<()> {
    if register {
        if app.global_shortcut().is_registered(key) {
            return Err(AppError::ShortcutInUse);
        }
        app.global_shortcut().register(key).map_err(binding_error)
    } else {
        app.global_shortcut().unregister(key)
            .map_err(|e| AppError::Internal(format!("连续粘贴快捷键注销失败: {e}")))
    }
}

fn sequential_active(settings: &SettingsState, key: Shortcut) -> bool {
    !settings.lightweight_mode.load(Ordering::Relaxed)
        && (!hotkeys_suppressed() || key == Shortcut::new(Some(Modifiers::SUPER), Code::KeyV))
}

// Synchronous settings commands run on the UI thread. Acquire the new key
// before releasing ours, and only touch the sequential binding. When inactive,
// a newly configured shortcut is probed and immediately released.
fn switch_binding(
    old: Option<Shortcut>, candidate: Option<Shortcut>, active: bool,
    mut set: impl FnMut(Shortcut, bool) -> AppResult<()>,
    persist: impl FnOnce() -> AppResult<()>,
) -> AppResult<()> {
    let added = candidate.filter(|key| Some(*key) != old);
    if let Some(key) = added {
        set(key, true)?;
        if !active { set(key, false)?; }
    }
    let removed = old.filter(|key| !active || Some(*key) != candidate);
    let result = (|| {
        if let Some(key) = removed { set(key, false)?; }
        if let Err(error) = persist() {
            if let Some(key) = removed { set(key, true)?; }
            return Err(error);
        }
        Ok(())
    })();
    if result.is_err() && active {
        if let Some(key) = added { set(key, false)?; }
    }
    result
}

pub(super) fn update_sequential_binding(
    app: &AppHandle, settings: &SettingsState, candidate: Option<&str>, enabled: bool,
    persist: impl FnOnce() -> AppResult<()>,
) -> AppResult<()> {
    let key = candidate.map(|name| validate_sequential(settings, name)).transpose()?;
    let old = if settings.sequential_mode.load(Ordering::Relaxed) {
        // Legacy settings may duplicate another action. Never unregister that key.
        sequential_shortcut(settings).ok().filter(|old| app.global_shortcut().is_registered(*old))
    } else {
        None
    };
    let active = enabled && key.is_some_and(|key| sequential_active(settings, key));
    switch_binding(old, key, active, |key, on| set_binding(app, key, on), persist)
}

// Only the default binding may fall back. A key explicitly recorded in
// settings must either register exactly as requested or keep the old one.
fn choose_sequential_key(
    preferred: &str,
    current: &str,
    mut try_key: impl FnMut(&str) -> AppResult<()>,
) -> AppResult<String> {
    if !preferred.eq_ignore_ascii_case("Alt+V") {
        try_key(preferred)?;
        return Ok(preferred.to_owned());
    }
    // Keep the same key throughout a session, including after fullscreen.
    let candidates = ["Alt+V", "Alt+Shift+V", "Ctrl+Alt+V", "Ctrl+Alt+Shift+V"];
    let current = candidates.iter().copied().find(|s| s.eq_ignore_ascii_case(current));
    for candidate in current.into_iter().chain(candidates.into_iter().filter(|s| Some(*s) != current)) {
        match try_key(candidate) {
            Ok(()) => return Ok(candidate.to_owned()),
            Err(AppError::ShortcutInUse | AppError::Validation(_)) => continue,
            Err(error) => return Err(error),
        }
    }
    Err(AppError::ShortcutInUse)
}

pub(super) fn enable_sequential_binding(
    app: &AppHandle, settings: &SettingsState, persist: impl Fn() -> AppResult<()>,
) -> AppResult<String> {
    let preferred = settings.preferred_sequential_hotkey.lock().unwrap().clone();
    let current = settings.sequential_paste_hotkey.lock().unwrap().clone();
    choose_sequential_key(&preferred, &current, |candidate| {
        update_sequential_binding(app, settings, Some(candidate), true, &persist)
    })
}

pub(crate) fn sync_sequential_hotkey(app: &AppHandle) -> AppResult<()> {
    let settings = app.state::<SettingsState>();
    if !settings.sequential_mode.load(Ordering::Relaxed) { return Ok(()); }
    if let Ok(key) = sequential_shortcut(&settings) {
        let registered = app.global_shortcut().is_registered(key);
        if !sequential_active(&settings, key) {
            if registered { set_binding(app, key, false)?; }
            return Ok(());
        }
        if registered { return Ok(()); }
    }
    let bound = enable_sequential_binding(app, &settings, || Ok(()));
    // Even if no shortcut is available after resume, preserve the queue and
    // expose that state instead of advertising a key that belongs to another app.
    let effective = bound.as_ref().cloned().unwrap_or_default();
    let old = std::mem::replace(&mut *settings.sequential_paste_hotkey.lock().unwrap(), effective.clone());
    if old != effective {
        let _ = app.emit("sequential-hotkey-changed", &effective);
    }
    bound.map(|_| ())
}

// RegisterHotKey consumes the keystroke before its callback. Release our
// registrations on entry, and rebuild from current settings on exit. Serialize
// with the synchronous settings commands on the UI thread and recheck there
// because foreground changes can arrive in rapid succession.
pub(crate) fn sync_fullscreen_hotkeys() {
    if hotkeys_suppressed() == HOTKEYS_SUSPENDED.load(Ordering::Relaxed) {
        return;
    }
    if let Some(app) = GLOBAL_APP_HANDLE.get() {
        let _ = app.run_on_main_thread(move || {
            if hotkeys_suppressed() != HOTKEYS_SUSPENDED.load(Ordering::Relaxed) {
                if let Err(error) = refresh_hotkeys(app) {
                    crate::error!("Failed to restore shortcuts: {error}");
                }
            }
        });
    }
}

#[tauri::command]
pub fn register_hotkey(app_handle: AppHandle, hotkey: String) -> AppResult<()> {
    crate::info!(">>> [DEBUG] Registering hotkey: {}", hotkey);
    let settings = app_handle.state::<SettingsState>();
    // Startup also calls this with the existing main key. Give that key
    // priority if a legacy configuration contains duplicate shortcuts.
    if *settings.main_hotkey.lock().unwrap() != hotkey {
        check_sequential_conflict(&settings, &hotkey)?;
    }
    {
        let mut guard = HOTKEY_STRING.lock().unwrap();
        *guard = hotkey.clone();
    }

    *settings.main_hotkey.lock().unwrap() = hotkey;

    refresh_hotkeys(&app_handle)
}

pub(crate) fn refresh_hotkeys(app_handle: &AppHandle) -> AppResult<()> {
    let suspended = hotkeys_suppressed();
    let settings = app_handle.state::<SettingsState>();
    let hotkey = settings.main_hotkey.lock().unwrap().clone();
    app_handle.global_shortcut().unregister_all()
        .map_err(|e| AppError::Internal(format!("快捷键注销失败: {e}")))?;
    HOTKEYS_SUSPENDED.store(suspended, Ordering::Relaxed);

    let main_result = if !should_register(&hotkey, true, suspended) {
        Ok(())
    } else {
        normalize_shortcut_string(&hotkey).parse::<Shortcut>()
            .map_err(|e| AppError::Validation(format!("快捷键格式无效: {e:?}")))
            .and_then(|shortcut| app_handle.global_shortcut().register(shortcut)
                .map_err(|e| AppError::Internal(format!("快捷键注册失败: {e:?}"))))
    };

    // Check and register other hotkeys
    let register_other = |val: String, name: &str| {
        if should_register(&val, false, suspended) {
            let norm = normalize_shortcut_string(&val);
            if let Ok(shortcut) = norm.parse::<Shortcut>() {
                let res = app_handle.global_shortcut().register(shortcut);
                crate::info!(">>> [DEBUG] Register {} result: {:?}", name, res);
            }
        }
    };

    register_other(settings.rich_paste_hotkey.lock().unwrap().clone(), "rich");
    register_other(settings.search_hotkey.lock().unwrap().clone(), "search");

    main_result.and(sync_sequential_hotkey(app_handle))
}

#[tauri::command]
pub fn test_hotkey_available(app_handle: AppHandle, hotkey: String) -> AppResult<bool> {
    crate::info!(">>> [DEBUG] Testing hotkey available: {}", hotkey);
    if hotkey.is_empty() || hotkey.eq_ignore_ascii_case("MouseMiddle") || hotkey.eq_ignore_ascii_case("MButton") || crate::app::hooks::is_win_v_hotkey(&hotkey) {
        return Ok(true);
    }

    let normalized = normalize_shortcut_string(&hotkey);
    crate::info!(">>> [DEBUG] Testing normalized: {}", normalized);
    let shortcut = match normalized.parse::<Shortcut>() {
        Ok(s) => s,
        Err(e) => {
            crate::info!(">>> [DEBUG] Test parse failed: {:?}", e);
            return Err(AppError::Validation("快捷键格式无效".to_string()));
        }
    };

    // An availability probe must never restore a suspended shortcut or drop
    // the other configured shortcuts.
    if app_handle.global_shortcut().is_registered(shortcut) {
        return Ok(true);
    }
    match app_handle.global_shortcut().register(shortcut) {
        Ok(_) => {
            let _ = app_handle.global_shortcut().unregister(shortcut);
            Ok(true)
        },
        Err(e) => {
            let err_str = format!("{:?}", e);
            crate::error!(">>> [DEBUG] Test register failed: {}", err_str);
            let user_msg = if err_str.contains("AlreadyRegistered") {
                "该快捷键已被其他程序占用".to_string()
            } else {
                "快捷键不可用".to_string()
            };
            Err(AppError::Internal(user_msg))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{binding_error, choose_sequential_key, parse_sequential, should_register, switch_binding, AppError, Shortcut};

    #[test]
    fn default_sequence_uses_an_available_key_without_overwriting_the_preference() {
        let mut tried = Vec::new();
        let chosen = choose_sequential_key("Alt+V", "Alt+V", |name| {
            tried.push(name.to_owned());
            if name == "Alt+V" {
                Err(binding_error(tauri_plugin_global_shortcut::Error::GlobalHotkey(
                    "HotKey already registered: HotKey { mods: Modifiers(ALT), key: KeyV, id: 65576 }".into()
                )))
            } else { Ok(()) }
        }).unwrap();
        assert_eq!(chosen, "Alt+Shift+V");
        assert_eq!(tried, ["Alt+V", "Alt+Shift+V"]);
        let resumed = choose_sequential_key("Alt+V", &chosen, |_| Ok(())).unwrap();
        assert_eq!(resumed, chosen);
        assert_eq!(choose_sequential_key("Alt+V", "Alt+V", |_| Ok(())).unwrap(), "Alt+V");
    }

    #[test]
    fn fallback_skips_reserved_keys_and_stops_on_custom_or_storage_errors() {
        let result = choose_sequential_key("Alt+V", "", |key| match key {
            "Alt+V" => Err(AppError::ShortcutInUse),
            "Alt+Shift+V" => Err(AppError::Validation("already used in app".into())),
            _ => Ok(()),
        });
        assert_eq!(result.unwrap(), "Ctrl+Alt+V");
        let all_busy = choose_sequential_key("Alt+V", "", |_| Err(AppError::ShortcutInUse));
        assert!(matches!(all_busy, Err(AppError::ShortcutInUse)));
        let custom = choose_sequential_key("Ctrl+F8", "", |key| {
            assert_eq!(key, "Ctrl+F8");
            Err(AppError::ShortcutInUse)
        });
        assert!(matches!(custom, Err(AppError::ShortcutInUse)));
        let storage = choose_sequential_key("Alt+V", "", |key| {
            assert_eq!(key, "Alt+V");
            Err(AppError::Database("readonly".into()))
        });
        assert!(matches!(storage, Err(AppError::Database(_))));
    }

    #[test]
    fn sequential_rejects_invalid_reserved_and_equivalent_shortcuts() {
        let other = ["Win+V", "Ctrl+Alt+S", "Ctrl+Shift+Z"];
        for key in ["", "MouseMiddle", "Ctrl+", "Ctrl+C", "Control+KeyV", "Ctrl+F",
                    "Ctrl+Insert", "Shift+Insert", "Super+V", "Alt+Control+S", "Shift+Ctrl+Z"] {
            assert!(parse_sequential(key, other).is_err(), "{key}");
        }
        for key in ["Alt+V", "Ctrl+Shift+V", "Ctrl+F8"] {
            assert!(parse_sequential(key, other).is_ok(), "{key}");
        }
    }

    #[test]
    fn sequential_registration_conflict_and_write_failure_preserve_old_binding() {
        let old = "Alt+V".parse::<Shortcut>().unwrap();
        let new = "Ctrl+F8".parse::<Shortcut>().unwrap();
        let mut operations = Vec::new();
        let blocked = switch_binding(Some(old), Some(new), true, |key, enable| {
            operations.push((key, enable));
            Err(AppError::Internal("busy".into()))
        }, || panic!("must not persist unavailable key"));
        assert!(blocked.is_err());
        assert_eq!(operations, [(new, true)]);

        operations.clear();
        let failed = switch_binding(Some(old), Some(new), true, |key, enable| {
            operations.push((key, enable));
            Ok(())
        }, || Err(AppError::Database("read-only".into())));
        assert!(failed.is_err());
        assert_eq!(operations, [(new, true), (old, false), (old, true), (new, false)]);
    }

    #[test]
    fn sequential_probe_disable_and_identical_key_do_not_change_other_bindings() {
        let key = "Alt+V".parse::<Shortcut>().unwrap();
        let mut operations = Vec::new();
        let mut set = |key, enable| {
            operations.push((key, enable));
            Ok(())
        };
        switch_binding(None, Some(key), false, &mut set, || Ok(())).unwrap();
        switch_binding(None, Some(key), true, &mut set, || Ok(())).unwrap();
        switch_binding(Some(key), Some(key), true, &mut set, || Ok(())).unwrap();
        switch_binding(Some(key), None, false, &mut set, || Ok(())).unwrap();
        assert_eq!(operations, [(key, true), (key, false), (key, true), (key, false)]);
    }

    #[test]
    fn fullscreen_releases_only_non_win_v_registrations() {
        for (key, main) in [("Alt+C", true), ("Ctrl+F8", true), ("Alt+V", false),
                            ("Ctrl+Shift+Z", false), ("Win+Shift+V", false)] {
            assert!(should_register(key, main, false));
            assert!(!should_register(key, main, true));
        }
        for suspended in [false, true] {
            assert!(!should_register("Win+V", true, suspended));
            assert!(!should_register("MouseMiddle", true, suspended));
            assert!(!should_register("", false, suspended));
            assert!(should_register("Super+V", false, suspended));
        }
    }
}
