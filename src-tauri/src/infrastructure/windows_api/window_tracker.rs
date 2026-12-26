use std::path::Path;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL,
};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::ProcessStatus::GetModuleFileNameExW;
use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT,
};
use crate::global_state::{
    LAST_ACTIVE_HWND, RECENT_FOREGROUND_RING, RECENT_FOREGROUND_LEN, RECENT_FOREGROUND_HEAD,
};

#[derive(Debug, Clone, Default)]
pub struct ActiveAppInfo {
    pub app_name: String,
    pub process_path: Option<String>,
}

fn unknown_app_info() -> ActiveAppInfo {
    ActiveAppInfo {
        app_name: "Unknown".to_string(),
        process_path: None,
    }
}

fn resolve_app_info_from_hwnd(hwnd: HWND) -> Option<ActiveAppInfo> {
    if hwnd.0.is_null() {
        return None;
    }

    unsafe {
        let mut process_id = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
        if process_id == 0 {
            return None;
        }

        let process_handle = OpenProcess(
            PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
            false,
            process_id,
        );

        if let Ok(handle) = process_handle {
            let mut path_buf = [0u16; 1024];
            let path_len = GetModuleFileNameExW(Some(handle), None, &mut path_buf);
            let info = if path_len > 0 {
                let path_str = String::from_utf16_lossy(&path_buf[..path_len as usize]);
                ActiveAppInfo {
                    app_name: Path::new(&path_str)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Unknown")
                        .to_string(),
                    process_path: Some(path_str),
                }
            } else {
                ActiveAppInfo {
                    app_name: "Unknown".to_string(),
                    process_path: None,
                }
            };
            let _ = CloseHandle(handle);
            if info.process_path.is_some() {
                Some(info)
            } else {
                None
            }
        } else {
            None
        }
    }
}

pub fn get_active_app_info() -> ActiveAppInfo {
    unsafe {
        let hwnd = GetForegroundWindow();
        if is_own_process_window(hwnd) || is_system_focus_window(hwnd) {
            return unknown_app_info();
        }
        resolve_app_info_from_hwnd(hwnd).unwrap_or_else(unknown_app_info)
    }
}

// Only inspect the title of the current source window. Never attach a PDF
// title to a clipboard entry, or attribute another app's foreground title to it.
pub fn source_window_title(source_app: &str) -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let info = resolve_app_info_from_hwnd(hwnd)?;
        if !info.app_name.eq_ignore_ascii_case(source_app) { return None; }
        let mut buffer = [0u16; 1024];
        let count = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer);
        if count <= 0 { return None; }
        Some(String::from_utf16_lossy(&buffer[..count as usize]))
    }
}

const RECENT_RING_CAP: usize = 8;

/// 把一个前台窗口快照压入环形队列（最新在前回放）。相同值连续重复时忽略，
/// 避免长时间停留在同一应用时把更早的候选顶出去。
pub fn push_recent_foreground(hwnd_val: usize) {
    if hwnd_val == 0 {
        return;
    }
    let len = RECENT_FOREGROUND_LEN.load(Ordering::SeqCst) as usize;
    let head = RECENT_FOREGROUND_HEAD.load(Ordering::SeqCst) as usize;
    if len > 0 {
        let top = (head + RECENT_RING_CAP - 1) % RECENT_RING_CAP;
        if RECENT_FOREGROUND_RING[top].load(Ordering::SeqCst) == hwnd_val {
            return;
        }
    }
    let slot = (head + len) % RECENT_RING_CAP;
    RECENT_FOREGROUND_RING[slot].store(hwnd_val, Ordering::SeqCst);
    if len < RECENT_RING_CAP {
        RECENT_FOREGROUND_LEN.store(len + 1, Ordering::SeqCst);
    } else {
        RECENT_FOREGROUND_HEAD.store((head + 1) % RECENT_RING_CAP, Ordering::SeqCst);
    }
}

/// 按从新到旧的顺序回放最近前台窗口快照。
pub fn recent_foreground_candidates() -> Vec<usize> {
    let len = (RECENT_FOREGROUND_LEN.load(Ordering::SeqCst) as usize).min(RECENT_RING_CAP);
    let head = RECENT_FOREGROUND_HEAD.load(Ordering::SeqCst) as usize;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let idx = (head + len - 1 - i) % RECENT_RING_CAP;
        let v = RECENT_FOREGROUND_RING[idx].load(Ordering::SeqCst);
        if v != 0 {
            out.push(v);
        }
    }
    out
}

/// 粘贴目标有效性：非空、不是本进程窗口、不是任务栏/Shell、窗口仍存在且可见。
pub fn is_valid_paste_target(hwnd_val: usize) -> bool {
    if hwnd_val == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_val as *mut core::ffi::c_void);
    unsafe {
        if hwnd.0.is_null() {
            return false;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
        if process_id == 0 || process_id == GetCurrentProcessId() {
            return false;
        }
        if is_system_focus_window(hwnd) {
            return false;
        }
        IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool()
    }
}

pub fn get_clipboard_source_app_info() -> ActiveAppInfo {    unsafe {
        if let Ok(owner_hwnd) = GetClipboardOwner() {
            if !owner_hwnd.0.is_null() && !is_own_process_window(owner_hwnd) {
                if let Some(info) = resolve_app_info_from_hwnd(owner_hwnd) {
                    return info;
                }
            }
        }

        let foreground_hwnd = GetForegroundWindow();
        if !foreground_hwnd.0.is_null()
            && !is_own_process_window(foreground_hwnd)
            && !is_system_focus_window(foreground_hwnd)
        {
            if let Some(info) = resolve_app_info_from_hwnd(foreground_hwnd) {
                return info;
            }
        }

        let last_active = LAST_ACTIVE_HWND.load(Ordering::SeqCst);
        if last_active != 0 {
            let hwnd = HWND(last_active as *mut core::ffi::c_void);
            if let Some(info) = resolve_app_info_from_hwnd(hwnd) {
                return info;
            }
        }
    }

    unknown_app_info()
}

pub fn start_window_tracking(_app_handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        unsafe {
            // Register hook to monitor window foreground changes
            let _hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(event_hook_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );

            // Keep the thread alive and processing messages
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
                windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
            }
        }
    });
}

fn is_own_process_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    }
    process_id != 0 && process_id == unsafe { GetCurrentProcessId() }
}

pub fn is_window_visible(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

fn is_system_focus_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return true;
    }

    is_system_class(&window_class(hwnd))
}

fn window_class(hwnd: HWND) -> String {
    let mut class_name = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut class_name) };
    String::from_utf16_lossy(&class_name[..len.max(0) as usize])
}

fn is_system_class(class: &str) -> bool {
    matches!(
        class,
        // Taskbar / tray / shell surfaces (these should NOT receive paste)
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "TrayNotifyWnd"
            | "NotifyIconOverflowWindow"
            | "ReBarWindow32"
            | "MSTaskSwWClass"
            // Note: Progman and WorkerW (desktop windows) are intentionally NOT filtered
            // because users may need to paste when renaming files on the desktop
            | "Button"
            // System UI overlays that should NOT receive paste
            | "ImmersiveLauncher"
            | "ShellExperienceHost"
            | "TaskSwitcherWnd"
            | "MultitaskingViewFrame"
            // Note: Windows.UI.Core.CoreWindow, SearchUI, Cortana, XamlExplorerHostIslandWindow,
            // and ApplicationFrameWindow are intentionally NOT filtered because users may need
            // to paste in Windows search box and other UWP app input fields
    )
}

fn covers_monitor(client: &RECT, monitor: &RECT) -> bool {
    client.left <= monitor.left && client.top <= monitor.top
        && client.right >= monitor.right && client.bottom >= monitor.bottom
}

/// Compare the client area, not the outer frame: maximized windows may have
/// invisible resize borders overlapping the taskbar or a neighbouring screen.
pub fn foreground_is_fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || is_own_process_window(hwnd)
            || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool()
        {
            return false;
        }
        let class = window_class(hwnd);
        if matches!(class.as_str(), "Progman" | "WorkerW") || is_system_class(&class) {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut client = RECT::default();
        let mut origin = POINT::default();
        if monitor.0.is_null() || !GetMonitorInfoW(monitor, &mut info).as_bool()
            || GetClientRect(hwnd, &mut client).is_err()
            || !ClientToScreen(hwnd, &mut origin).as_bool()
        {
            return false;
        }
        client.left = origin.x;
        client.top = origin.y;
        client.right += origin.x;
        client.bottom += origin.y;
        covers_monitor(&client, &info.rcMonitor)
    }
}

unsafe extern "system" fn event_hook_callback(
    _h_win_event_hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _dw_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && !hwnd.0.is_null() {
        // Also refresh when switching back to our own window or the desktop.
        crate::app::commands::hotkey_cmd::sync_fullscreen_hotkeys();

        // Skip hidden windows
        if !unsafe { IsWindowVisible(hwnd).as_bool() } {
            return;
        }

        // Skip our own app windows
        if is_own_process_window(hwnd) {
            return;
        }

        // Skip system/shell windows that shouldn't receive paste
        if is_system_focus_window(hwnd) {
            return;
        }

        // Only store valid user windows (this is the "Save" part)
        LAST_ACTIVE_HWND.store(hwnd.0 as usize, Ordering::SeqCst);
        push_recent_foreground(hwnd.0 as usize);
        // println!("[DEBUG] Hook captured last focus HWND: {}", hwnd.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_uses_the_whole_monitor_in_screen_coordinates() {
        let screen = RECT { left: -1920, top: -240, right: 0, bottom: 840 };
        assert!(covers_monitor(&screen, &screen));
        assert!(covers_monitor(&RECT { left: -1930, right: 40, ..screen }, &screen));
        assert!(!covers_monitor(&RECT { bottom: 800, ..screen }, &screen));
        assert!(!covers_monitor(&RECT { top: -210, ..screen }, &screen));
        assert!(!covers_monitor(&RECT { left: 0, right: 1920, ..screen }, &screen));
    }
}
