use crate::app_state::SettingsState;
use crate::database::DbState;
use crate::infrastructure::repository::settings_repo::SettingsRepository;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager, State};
use crate::error::{AppResult, AppError};
use super::hotkey_cmd::{
    check_sequential_conflict, enable_sequential_binding, refresh_hotkeys, set_fullscreen_policy,
    sync_fullscreen_hotkeys, update_sequential_binding,
};

#[tauri::command]
pub fn set_sequential_mode(
    app_handle: AppHandle,
    state: State<'_, SettingsState>,
    enabled: bool,
) -> AppResult<String> {
    let db_state = app_handle.state::<DbState>();
    let persist = || {
        db_state.settings_repo.set("app.sequential_mode", &enabled.to_string()).map_err(AppError::from)
    };
    let effective = if enabled {
        enable_sequential_binding(&app_handle, &state, persist)?
    } else {
        update_sequential_binding(&app_handle, &state, None, false, persist)?;
        state.preferred_sequential_hotkey.lock().unwrap().clone()
    };
    *state.sequential_paste_hotkey.lock().unwrap() = effective.clone();
    state.sequential_mode.store(enabled, Ordering::Relaxed);
    if !enabled {
        crate::services::paste_queue::clear(&app_handle);
    }
    Ok(effective)
}

#[tauri::command]
pub fn set_sequential_hotkey(
    app_handle: AppHandle,
    state: State<'_, SettingsState>,
    hotkey: String,
) -> AppResult<()> {
    let enabled = state.sequential_mode.load(Ordering::Relaxed);
    let hotkey = hotkey.trim();
    let db_state = app_handle.state::<DbState>();
    update_sequential_binding(&app_handle, &state, Some(hotkey), enabled, || {
        db_state.settings_repo.set("app.sequential_hotkey", hotkey).map_err(AppError::from)
    })?;
    *state.preferred_sequential_hotkey.lock().unwrap() = hotkey.to_owned();
    *state.sequential_paste_hotkey.lock().unwrap() = hotkey.to_owned();
    Ok(())
}

#[tauri::command]
pub fn set_rich_paste_hotkey(
    app_handle: AppHandle,
    state: State<'_, SettingsState>,
    hotkey: String,
) -> AppResult<()> {
    check_sequential_conflict(&state, &hotkey)?;
    *state.rich_paste_hotkey.lock().unwrap() = hotkey.clone();
    let _ = refresh_hotkeys(&app_handle);
    let db_state = app_handle.state::<DbState>();
    db_state.settings_repo.set("app.rich_paste_hotkey", &hotkey).map_err(AppError::from)
}

#[tauri::command]
pub fn set_search_hotkey(
    app_handle: AppHandle,
    state: State<'_, SettingsState>,
    hotkey: String,
) -> AppResult<()> {
    check_sequential_conflict(&state, &hotkey)?;
    *state.search_hotkey.lock().unwrap() = hotkey.clone();
    let _ = refresh_hotkeys(&app_handle);
    let db_state = app_handle.state::<DbState>();
    db_state.settings_repo.set("app.search_hotkey", &hotkey).map_err(AppError::from)
}

#[tauri::command]
pub fn set_deduplication(app_handle: AppHandle, state: State<'_, crate::app_state::SettingsState>, enabled: bool) {
    state.deduplicate.store(enabled, Ordering::Relaxed);
    let db_state = app_handle.state::<DbState>();
    let _ = db_state.settings_repo.set("app.deduplicate", &enabled.to_string());
}

#[tauri::command]
pub fn save_setting(
    app_handle: AppHandle,
    db_state: State<'_, DbState>,
    settings_state: State<'_, crate::app_state::SettingsState>,
    key: String,
    value: String,
) -> AppResult<()> {
    match key.as_str() {
        "app.disable_hotkeys_fullscreen" => {
            db_state.settings_repo.set(&key, &value).map_err(AppError::from)?;
            set_fullscreen_policy(value == "true");
            sync_fullscreen_hotkeys();
            return Ok(());
        },
        "app.arrow_key_selection" => {
            settings_state.arrow_key_selection.store(value == "true", Ordering::Relaxed);
        },
        "app.sequential_mode" => {
            return set_sequential_mode(app_handle, settings_state, value == "true").map(|_| ());
        },
        "app.sequential_hotkey" => {
            return set_sequential_hotkey(app_handle, settings_state, value);
        },
        "app.hotkey" | "app.search_hotkey" | "app.rich_paste_hotkey" => {
            check_sequential_conflict(&settings_state, &value)?;
        },
        "app.deduplicate" => {
            settings_state.deduplicate.store(value == "true", Ordering::Relaxed);
        },
        "app.quick_paste_enabled" => {
            settings_state.quick_paste_enabled.store(value == "true", Ordering::Relaxed);
        },
        "app.sound_enabled" => {
            settings_state.sound_enabled.store(value == "true", Ordering::Relaxed);
        },
        "app.persistent" => {
            settings_state.persistent.store(value != "false", Ordering::Relaxed);
        },
        "app.capture_files" => {
            settings_state.capture_files.store(value != "false", Ordering::Relaxed);
        },
        "app.clean_link_tracking" | "app.merge_pdf_lines" => {
            db_state.settings_repo.set(&key, &value).map_err(AppError::from)?;
            let flag = if key == "app.clean_link_tracking" {
                &settings_state.clean_link_tracking
            } else {
                &settings_state.merge_pdf_lines
            };
            flag.store(value != "false", Ordering::Relaxed);
            return Ok(());
        },
        "app.capture_rich_text" => {
            settings_state.capture_rich_text.store(value == "true", Ordering::Relaxed);
        },
        "app.silent_start" => {
            settings_state.silent_start.store(value != "false", Ordering::Relaxed);
        },
        "app.delete_after_paste" => {
            settings_state.delete_after_paste.store(value == "true", Ordering::Relaxed);
        },
        "app.privacy_protection" => {
            settings_state.privacy_protection.store(value == "true", Ordering::Relaxed);
        },
        "app.edge_docking" => {
            settings_state.edge_docking.store(value == "true", Ordering::Relaxed);
        },
        "app.follow_mouse" => {
            settings_state.follow_mouse.store(value != "false", Ordering::Relaxed);
        },
        "app.follow_caret" => {
            settings_state.follow_caret.store(value == "true", Ordering::Relaxed);
        },
        "app.hide_tray_icon" => {
            settings_state.hide_tray_icon.store(value == "true", Ordering::Relaxed);
        },
        "app.paste_method" => {
            if let Ok(mut guard) = settings_state.paste_method.lock() {
                *guard = value.clone();
            }
        },
        _ => {}
    }

    db_state.settings_repo.set(&key, &value).map_err(AppError::from)?;
    if key == "app.language" {
        crate::services::image_ocr::refresh_index(&app_handle);
    }
    Ok(())
}

#[tauri::command]
pub fn set_ignore_blur(ignore: bool) {
    crate::IGNORE_BLUR.store(ignore, Ordering::Relaxed);
}

#[tauri::command]
pub fn set_window_pinned(app_handle: AppHandle, state: State<'_, DbState>, pinned: bool) {
    crate::WINDOW_PINNED.store(pinned, Ordering::Relaxed);
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.set_always_on_top(pinned);
        let _ = window.set_focusable(false);
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE};
            if let Ok(hwnd) = window.hwnd() {
                unsafe {
                    let ex_style = GetWindowLongPtrW(HWND(hwnd.0), GWL_EXSTYLE);
                    let _ = SetWindowLongPtrW(HWND(hwnd.0), GWL_EXSTYLE, ex_style | WS_EX_NOACTIVATE.0 as isize);
                }
            }
        }
    }
    let _ = state.settings_repo.set("app.window_pinned", &pinned.to_string());
}

#[tauri::command]
pub fn get_settings(
    state: State<'_, DbState>,
    settings: State<'_, SettingsState>,
) -> AppResult<std::collections::HashMap<String, String>> {
    let mut values = state.settings_repo.get_all().map_err(AppError::from)?;
    if settings.sequential_mode.load(Ordering::Relaxed) {
        values.insert("app.sequential_hotkey".into(), settings.sequential_paste_hotkey.lock().unwrap().clone());
    }
    Ok(values)
}


#[tauri::command]
pub fn set_arrow_key_selection(
    state: State<'_, crate::app_state::SettingsState>,
    enabled: bool,
) -> AppResult<()> {
    state.arrow_key_selection.store(enabled, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn set_persistence(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.persistent.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.persistent", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_capture_files(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.capture_files.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.capture_files", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_capture_rich_text(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.capture_rich_text.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.capture_rich_text", &enabled.to_string()).map_err(AppError::from)
}


#[tauri::command]
pub fn set_silent_start(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.silent_start.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.silent_start", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_delete_after_paste(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.delete_after_paste.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.delete_after_paste", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_privacy_protection(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.privacy_protection.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.privacy_protection", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_privacy_protection_kinds(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    kinds: Vec<String>,
) -> AppResult<()> {
    let mut guard = state.privacy_protection_kinds.lock().unwrap();
    *guard = kinds.clone();
    let serialized = kinds.join(",");
    db_state.settings_repo.set("app.privacy_protection_kinds", &serialized).map_err(AppError::from)
}

#[tauri::command]
pub fn set_privacy_protection_custom_rules(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    rules: String,
) -> AppResult<()> {
    let list = rules.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    let mut guard = state.privacy_protection_custom_rules.lock().unwrap();
    *guard = list;
    db_state.settings_repo.set("app.privacy_protection_custom_rules", &rules).map_err(AppError::from)
}

#[tauri::command]
pub fn set_sound_enabled(
    state: State<'_, crate::app_state::SettingsState>,
    db_state: State<'_, DbState>,
    enabled: bool,
) -> AppResult<()> {
    state.sound_enabled.store(enabled, Ordering::Relaxed);
    db_state.settings_repo.set("app.sound_enabled", &enabled.to_string()).map_err(AppError::from)
}




#[tauri::command]
pub fn reset_settings(
    app: AppHandle,
    state: State<'_, DbState>,
    settings_state: State<'_, crate::app_state::SettingsState>,
) -> AppResult<()> {
    let machine_id = crate::app::system::get_machine_id();
    let new_id = format!("{}-0000-0000-0000-000000000000", machine_id);
    {
        let conn = state.conn.lock().unwrap();
        crate::database::reset_preferences(&conn, &new_id).map_err(AppError::from)?;
    }
    super::system_cmd::enable_default_startup();

    let main_hotkey = state.settings_repo.get("app.hotkey")?.unwrap_or_else(|| "Win+V".into());
    let seq_hotkey = state.settings_repo.get("app.sequential_hotkey").unwrap_or(Some("Alt+V".to_string())).unwrap_or("Alt+V".to_string());
    let rich_hotkey = state.settings_repo.get("app.rich_paste_hotkey").unwrap_or(Some("Ctrl+Shift+Z".to_string())).unwrap_or("Ctrl+Shift+Z".to_string());
    let search_hotkey = state.settings_repo.get("app.search_hotkey").unwrap_or(Some("".to_string())).unwrap_or("".to_string());
    // reset 会 clear + seed_defaults，paste_method 会回到默认值；内存缓存必须同步，
    // 否则重启前（relaunch 失败时）粘贴方式仍用旧值。
    let paste_method = state.settings_repo.get("app.paste_method").unwrap_or(Some("shift_insert".to_string())).unwrap_or("shift_insert".to_string());
    { let mut guard = settings_state.paste_method.lock().unwrap(); *guard = paste_method; }

    settings_state.persistent.store(true, Ordering::Relaxed);
    settings_state.capture_files.store(true, Ordering::Relaxed);
    settings_state.capture_rich_text.store(true, Ordering::Relaxed);
    settings_state.quick_paste_enabled.store(false, Ordering::Relaxed);
    settings_state.sound_enabled.store(true, Ordering::Relaxed);
    settings_state.privacy_protection.store(false, Ordering::Relaxed);
    settings_state.deduplicate.store(true, Ordering::Relaxed);
    settings_state.delete_after_paste.store(false, Ordering::Relaxed);
    settings_state.arrow_key_selection.store(true, Ordering::Relaxed);
    settings_state.sequential_mode.store(false, Ordering::Relaxed);
    settings_state.clean_link_tracking.store(true, Ordering::Relaxed);
    settings_state.merge_pdf_lines.store(true, Ordering::Relaxed);
    crate::services::paste_queue::clear(&app);
    { let mut guard = settings_state.main_hotkey.lock().unwrap(); *guard = main_hotkey.clone(); }
    { let mut guard = settings_state.preferred_sequential_hotkey.lock().unwrap(); *guard = seq_hotkey.clone(); }
    { let mut guard = settings_state.sequential_paste_hotkey.lock().unwrap(); *guard = seq_hotkey.clone(); }
    { let mut guard = settings_state.rich_paste_hotkey.lock().unwrap(); *guard = rich_hotkey.clone(); }
    { let mut guard = settings_state.search_hotkey.lock().unwrap(); *guard = search_hotkey.clone(); }
    { let mut guard = crate::global_state::HOTKEY_STRING.lock().unwrap(); *guard = main_hotkey.clone(); }

    set_fullscreen_policy(true);
    let _ = refresh_hotkeys(&app);

    Ok(())
}

#[tauri::command]
pub fn set_tray_visible(
    app_handle: AppHandle,
    state: State<'_, crate::app_state::SettingsState>,
    visible: bool,
) -> AppResult<()> {
    state.hide_tray_icon.store(!visible, Ordering::Relaxed);
    if let Some(tray) = app_handle.tray_by_id("main_tray") { let _ = tray.set_visible(visible); }
    let db_state = app_handle.state::<DbState>();
    db_state.settings_repo.set("app.hide_tray_icon", &(!visible).to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_edge_docking(
    app_handle: AppHandle,
    state: State<'_, crate::app_state::SettingsState>,
    enabled: bool,
) -> AppResult<()> {
    state.edge_docking.store(enabled, Ordering::Relaxed);
    let db_state = app_handle.state::<DbState>();
    db_state.settings_repo.set("app.edge_docking", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_follow_mouse(
    app_handle: AppHandle,
    state: State<'_, crate::app_state::SettingsState>,
    enabled: bool,
) -> AppResult<()> {
    state.follow_mouse.store(enabled, Ordering::Relaxed);
    let db_state = app_handle.state::<DbState>();
    db_state.settings_repo.set("app.follow_mouse", &enabled.to_string()).map_err(AppError::from)
}

#[tauri::command]
pub fn set_follow_caret(
    app_handle: AppHandle,
    state: State<'_, crate::app_state::SettingsState>,
    enabled: bool,
) -> AppResult<()> {
    state.follow_caret.store(enabled, Ordering::Relaxed);
    let db_state = app_handle.state::<DbState>();
    db_state.settings_repo.set("app.follow_caret", &enabled.to_string()).map_err(AppError::from)
}
