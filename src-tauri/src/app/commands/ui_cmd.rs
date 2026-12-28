use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_notification::NotificationExt;
use crate::app_state::SettingsState;
use crate::database::DbState;
use crate::error::{AppResult, AppError};
use crate::infrastructure::repository::settings_repo::SettingsRepository;

/// 前端诊断日志：写进同一个 KongYeClipboard.log，方便排查键盘/输入法路径。
#[tauri::command]
pub fn frontend_log(msg: String) {
    crate::info!("[FE] {}", msg);
}

#[derive(Debug, Serialize)]
pub struct PlatformInfo {
    pub platform: String,
    pub is_windows_10: bool,
    pub is_windows_11: bool,
}

#[tauri::command]
pub fn get_platform_info() -> PlatformInfo {
    #[cfg(target_os = "windows")]
    {
        let build = windows_version::OsVersion::current().build;
        let is_windows_11 = build >= 22000;
        let is_windows_10 = build >= 10240 && build < 22000;
        PlatformInfo {
            platform: "windows".to_string(),
            is_windows_10,
            is_windows_11,
        }
    }

    #[cfg(target_os = "macos")]
    {
        PlatformInfo {
            platform: "macos".to_string(),
            is_windows_10: false,
            is_windows_11: false,
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        PlatformInfo {
            platform: "other".to_string(),
            is_windows_10: false,
            is_windows_11: false,
        }
    }
}

/// Move and resize together without activating or revealing a dismissed preview.
#[tauri::command]
pub fn position_compact_preview(app: AppHandle, x: i32, y: i32, width: i32, height: i32) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
        let preview = app.get_webview_window(crate::app::window_manager::COMPACT_PREVIEW_LABEL)
            .ok_or_else(|| AppError::Internal("preview not available".into()))?;
        let hwnd = preview.hwnd().map_err(|e| AppError::Internal(e.to_string()))?;
        unsafe {
            SetWindowPos(windows::Win32::Foundation::HWND(hwnd.0 as _), None,
                x, y, width.max(1), height.max(1), SWP_NOACTIVATE | SWP_NOZORDER)
                .map_err(|e| AppError::Internal(e.to_string()))
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, x, y, width, height);
        Err(AppError::Internal("use portable preview placement".into()))
    }
}

/// 把一个(可能已经是 topmost 的)窗口重新抬到 topmost 带最上层,且不抢焦点。
///
/// 为什么需要它:Tauri 依赖的 tao 对 `set_always_on_top` 做了 diff —— 窗口标志
/// 没有变化时直接 return,连 SetWindowPos 都不会调用。预览窗创建时就带
/// `alwaysOnTop: true`,所以之后每次 `setAlwaysOnTop(true)` 都是空操作,
/// 一旦被其它 topmost 窗口(主面板每次显示都会把自己抬到最上层)盖住就再也上不来。
#[tauri::command]
pub fn raise_window_topmost(app: AppHandle, label: String) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            IsWindowVisible, SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE,
        };

        let window = app
            .get_webview_window(&label)
            .ok_or_else(|| AppError::Internal(format!("window not found: {}", label)))?;
        let hwnd_raw = window.hwnd().map_err(|e| AppError::Internal(e.to_string()))?;
        let hwnd = HWND(hwnd_raw.0 as _);
        unsafe {
            // 已隐藏的窗口直接跳过:对它置顶毫无意义。更重要的是,窗口命令走 tao
            // 事件循环、本命令走异步运行时,二者无顺序保证 —— 前端刚 hide() 完,
            // 一个滞后的置顶请求仍可能到达这里。若此处带任何强制显示标志
            // (如 SWP_SHOWWINDOW),就会把刚隐藏的预览窗"复活"到桌面(#54)。
            if !IsWindowVisible(hwnd).as_bool() {
                return Ok(());
            }

            // #54 的最后一道闸:主面板不可见时,预览窗不该是桌面上唯一可见的
            // 窗口。后端发起的隐藏(粘贴/ESC/点面板外/托盘)不会让前端 generation
            // 失效 —— 于是在途的 show() 落在 hide() 之后时,前端三道检查全都通过,
            // 置顶请求反而把残留的预览窗永久抬在桌面最上层。前端那条"过期也不
            // 隐藏"的路径收不到这里(它在 raise 之前就 return 了),所以两边都要管。
            if label == crate::app::window_manager::COMPACT_PREVIEW_LABEL {
                let main_visible = match app.get_webview_window("main") {
                    Some(main) => match main.hwnd() {
                        Ok(h) => IsWindowVisible(HWND(h.0 as _)).as_bool(),
                        Err(_) => false,
                    },
                    None => false,
                };
                if !main_visible {
                    let _ = window.hide();
                    crate::info!("[DEBUG] Main panel not visible -> hid leftover compact preview (#54)");
                    return Ok(());
                }
            }

            // HWND_NOTOPMOST → HWND_TOPMOST 是 Windows 上"重新置顶但不激活"的经典做法:
            // 只调一次 HWND_TOPMOST 时,若窗口已在 topmost 带内,并不会重新排到带顶。
            // 注意:绝不带 SWP_SHOWWINDOW —— 本命令只调整 Z 序,不改变可见性。
            let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, label);
        Ok(())
    }
}

#[tauri::command]
pub fn send_system_notification(app: AppHandle, title: String, body: String) -> AppResult<()> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|err| AppError::Internal(format!("发送系统通知失败: {}", err)))?;

    Ok(())
}

#[tauri::command]
pub fn set_theme(
    window: WebviewWindow,
    state: State<'_, SettingsState>,
    db_state: State<'_, DbState>,
    _theme: String,
    color_mode: Option<String>,
    window_shadow_enabled: Option<bool>,
    vibrancy_enabled: Option<bool>,
) -> AppResult<bool> {
    let is_preview = window.label() == crate::app::window_manager::COMPACT_PREVIEW_LABEL;
    let persisted = |key| db_state.settings_repo.get(key).ok().flatten();
    let show_shadow = window_shadow_enabled
        .unwrap_or_else(|| persisted("app.window_shadow_enabled").as_deref() == Some("true"));
    let use_vibrancy = vibrancy_enabled
        .unwrap_or_else(|| persisted("app.vibrancy_enabled").as_deref() != Some("false"));

    if !is_preview {
        if let Ok(mut guard) = state.theme.lock() {
            *guard = "fluent".to_string();
        }
    }
    
    #[cfg(target_os = "windows")]
    use windows::core::BOOL;
    #[cfg(target_os = "windows")]
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute,
        DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_TRANSIENTWINDOW,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    #[cfg(target_os = "windows")]
    use windows::Win32::Foundation::HWND;

    #[cfg(target_os = "windows")]
    fn is_system_dark_mode() -> bool {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize") {
            if let Ok(val) = key.get_value::<u32, _>("AppsUseLightTheme") {
                return val == 0;
            }
        }
        true
    }

    #[cfg(target_os = "windows")]
    let applied = {
        let hwnd = window.hwnd().map_err(|e| AppError::Internal(e.to_string()))?;
        let hwnd = HWND(hwnd.0 as _);
        let build = windows_version::OsVersion::current().build;

        let is_dark = match color_mode.as_deref() {
            Some("dark") => true,
            Some("light") => false,
            _ => is_system_dark_mode(),
        };

        let dark_mode = BOOL::from(is_dark);
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_mode as *const _ as _, std::mem::size_of::<BOOL>() as u32);
        }
        let clipped_glass = if window.label() == "main" || is_preview {
            // Both the shadow subclass and the compositor belong to Tao's UI
            // thread. Report success only after attaching the native visual.
            let host = window.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            window.run_on_main_thread(move || {
                let Ok(handle) = host.hwnd() else { return };
                let hwnd = HWND(handle.0);
                super::window_frame::apply(hwnd, build, show_shadow);
                let applied = build >= 22000 &&
                    super::window_glass::apply(host.label(), hwnd, use_vibrancy, is_dark);
                let _ = tx.send(applied);
            }).map_err(|e| AppError::Internal(e.to_string()))?;
            rx.recv().map_err(|e| AppError::Internal(e.to_string()))?
        } else {
            false
        };

        // window-vibrancy discards the native result. Only use transparent
        // surfaces when Windows has accepted the backdrop for this window.
        let applied = if clipped_glass {
            true
        } else if !use_vibrancy {
            if build >= 22000 {
                let _ = window_vibrancy::clear_mica(&window);
            } else {
                let _ = window_vibrancy::clear_blur(&window);
            }
            false
        } else if build >= 22000 {
            let set_backdrop = |attr, value: i32| unsafe {
                DwmSetWindowAttribute(hwnd, attr, &value as *const _ as _, 4).is_ok()
            };
            // Keep the main window's acrylic finish, falling back to Mica
            // and the original Windows 11 Mica attribute on older builds.
            set_backdrop(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0)
                || set_backdrop(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW.0)
                || (build < 22523 && set_backdrop(windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(1029), 1))
        } else if build >= 17763 {
            use windows::core::{s, w};
            use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
            #[repr(C)]
            struct CompositionData {
                attribute: u32,
                data: *mut std::ffi::c_void,
                size: usize,
            }
            type SetComposition = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;
            // Windows 10 WCA_ACCENT_POLICY with the existing blur tint.
            let mut policy = [3u32, 2, u32::from_le_bytes([20, 20, 20, 200]), 0];
            let mut data = CompositionData {
                attribute: 19,
                data: policy.as_mut_ptr().cast(),
                size: std::mem::size_of_val(&policy),
            };
            unsafe {
                GetModuleHandleW(w!("user32.dll")).ok()
                    .and_then(|dll| GetProcAddress(dll, s!("SetWindowCompositionAttribute")))
                    .is_some_and(|address| {
                        let apply: SetComposition = std::mem::transmute(address);
                        apply(hwnd, &mut data).as_bool()
                    })
            }
        } else {
            false
        };
        
        // Keep Tao shadow compensation off in both modes to preserve window dimensions.
        let _ = window.set_shadow(false);
        applied
    };
    #[cfg(not(target_os = "windows"))]
    let applied = false;
    
    #[cfg(target_os = "macos")]
    {
        if use_vibrancy {
            let _ = window_vibrancy::apply_vibrancy(&window, window_vibrancy::NSVisualEffectMaterial::UnderWindowBackground, None, None);
        }
    }
    
    if !is_preview {
        let _ = window.emit("theme-changed", "fluent");
    }
    Ok(applied)
}
