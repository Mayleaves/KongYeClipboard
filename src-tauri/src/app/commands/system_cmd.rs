use tauri::{AppHandle, Manager, State};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::atomic::Ordering;
use crate::global_state::EXIT_REQUESTED;
use serde_json;
use crate::app_state::AppDataDir;
use crate::error::{AppResult, AppError};
use crate::database::ENCRYPT_PREFIX;

#[tauri::command]
pub fn get_data_path(state: State<'_, AppDataDir>) -> AppResult<String> {
    let path = state.0.lock().unwrap();
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn open_folder(path: String) -> AppResult<()> {
    use std::process::Command;
    Command::new("explorer")
        .arg(path)
        .spawn()
        .map_err(|e| AppError::Internal(format!("Failed to open folder: {}", e)))?;
    Ok(())
}

#[tauri::command]
pub fn open_data_folder(state: State<'_, AppDataDir>) -> AppResult<()> {
    let path = state.0.lock().unwrap();
    let path_str = path.to_string_lossy().to_string();
    
    use std::process::Command;
    Command::new("explorer")
        .arg(path_str)
        .spawn()
        .map_err(|e| AppError::Internal(format!("Failed to open data folder: {}", e)))?;
    Ok(())
}

#[tauri::command]
pub fn open_file_with_default_app(file_path: String) -> AppResult<()> {
    use std::process::Command;
    Command::new("explorer")
        .arg(&file_path)
        .spawn()
        .map_err(|e| AppError::Internal(format!("Failed to open file: {}", e)))?;
    Ok(())
}

#[tauri::command]
pub fn open_file_location(file_path: String) -> AppResult<()> {
    use std::process::Command;
    Command::new("explorer")
        .arg("/select,")
        .arg(&file_path)
        .spawn()
        .map_err(|e| AppError::Internal(format!("Failed to open file location: {}", e)))?;
    Ok(())
}

// Windows treats registry value and task names case-insensitively. The
// "WinPaste" alias also covers the original lowercase HKCU Run value.
const OLD_NAMES: [&str; 2] = ["空叶剪贴板", "WinPaste"];
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVAL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn startup_command() -> std::io::Result<String> {
    Ok(format!("\"{}\" --minimized", std::env::current_exe()?.display()))
}

// A surviving upstream installation in another directory is independent.
// Never claim a registration merely because its name is a historical alias.
fn legacy_target_is_ours(command: &str, current_exe: &std::path::Path, missing: impl Fn(&std::path::Path) -> bool) -> bool {
    let command = command.trim().trim_end_matches(" --minimized").trim_matches('"');
    let path = std::path::Path::new(command);
    if !path.is_absolute() || command.as_bytes().get(1) != Some(&b':') || command.contains('\u{fffd}') {
        return false;
    }
    let Some(filename) = path.file_name().and_then(|f| f.to_str()) else { return false };
    let name = filename.to_ascii_lowercase();
    if !name.ends_with(".exe") { return false; }
    name == "空叶剪贴板.exe" || name.starts_with("空叶剪贴板_")
        || name == "空叶剪切板.exe" || name.starts_with("空叶剪切板_")
        || path.parent().zip(current_exe.parent()).is_some_and(|(a, b)|
            a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()))
        || missing(path)
}

fn owns_legacy_command(command: &str) -> bool {
    std::env::current_exe().is_ok_and(|exe|
        legacy_target_is_ours(command, &exe, |path| matches!(path.try_exists(), Ok(false))))
}

fn legacy_run_entries(key: &winreg::RegKey) -> Vec<&'static str> {
    OLD_NAMES.into_iter().filter(|name|
        key.get_value::<String, _>(name).is_ok_and(|command| owns_legacy_command(&command))
    ).collect()
}

fn optional<T>(value: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match value {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// Migrate only actual registrations, not app.autostart's default setting.
// Preserve Task Manager's disabled state when changing the Run value name.
fn update_run(enabled: bool, migrate_only: bool) -> std::io::Result<()> {
    use winreg::{enums::*, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = if enabled && !migrate_only {
        hkcu.create_subkey(RUN_KEY)?.0
    } else {
        let Some(key) = optional(hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ | KEY_WRITE))?
            else { return Ok(()) };
        key
    };
    let aliases = legacy_run_entries(&key);
    let previous = aliases.first().copied();
    if migrate_only && previous.is_none() { return Ok(()); }

    let current = optional(key.get_raw_value(crate::APP_DISPLAY_NAME))?;
    if enabled {
        if let Some(old) = previous.filter(|_| current.is_none()) {
            if let Some(approval) = optional(hkcu.open_subkey_with_flags(APPROVAL_KEY, KEY_READ | KEY_WRITE))? {
                if let Some(value) = optional(approval.get_raw_value(old))? {
                    approval.set_raw_value(crate::APP_DISPLAY_NAME, &value)?;
                }
            }
        }
        if !migrate_only || current.is_none() {
            key.set_value(crate::APP_DISPLAY_NAME, &startup_command()?)?;
        }
    } else {
        optional(key.delete_value(crate::APP_DISPLAY_NAME))?;
    }
    for old in aliases {
        if let Err(err) = optional(key.delete_value(old)) {
            if enabled && current.is_none() {
                let _ = key.delete_value(crate::APP_DISPLAY_NAME);
            }
            return Err(err);
        }
    }
    Ok(())
}

fn is_autostart_enabled() -> AppResult<bool> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let Some(key) = optional(RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY))?
        else { return Ok(false) };
    Ok(key.get_value::<String, _>(crate::APP_DISPLAY_NAME).is_ok() || !legacy_run_entries(&key).is_empty())
}

fn run_schtasks_silent(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::{ffi::OsStringExt, process::CommandExt};
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    // Resolve the system utility independently of the app folder and PATH,
    // including when Windows has elevated this one operation.
    let mut dir = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut dir)) } as usize;
    if len == 0 { return Err(std::io::Error::last_os_error()); }
    if len >= dir.len() { return Err(std::io::Error::other("System directory is too long")); }
    let system = std::path::PathBuf::from(std::ffi::OsString::from_wide(&dir[..len]));
    std::process::Command::new(system.join("schtasks.exe"))
        .args(args)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output()
}

fn task_exists(name: &str) -> bool {
    let Ok(out) = run_schtasks_silent(&["/Query", "/TN", name, "/XML"]) else { return false };
    if !out.status.success() { return false; }
    if name == crate::APP_DISPLAY_NAME { return true; }
    let xml = task_xml(&out.stdout);
    let Some((_, command)) = xml.split_once("<command>") else { return false };
    let Some((path, _)) = command.split_once("</command>") else { return false };
    owns_legacy_command(&path.replace("&quot;", "\"").replace("&amp;", "&"))
}

fn delete_task(name: &str) -> AppResult<()> {
    if task_exists(name) && !run_schtasks_silent(&["/Delete", "/TN", name, "/F"])?.status.success() {
        return Err(AppError::Validation("删除开机自启任务失败，请以管理员身份重试".into()));
    }
    Ok(())
}

fn is_autostart_admin_enabled() -> bool {
    std::iter::once(crate::APP_DISPLAY_NAME).chain(OLD_NAMES).any(task_exists)
}

fn set_autostart_admin(enabled: bool) -> AppResult<()> {
    if !enabled {
        for name in OLD_NAMES { delete_task(name)?; }
        return delete_task(crate::APP_DISPLAY_NAME);
    }
    if !check_is_admin() {
        return Err(AppError::Validation("需要管理员权限才能开启管理员开机自启动".into()));
    }
    // Never discard the old working registration before creation succeeds.
    let existed = task_exists(crate::APP_DISPLAY_NAME);
    let output = run_schtasks_silent(&[
        "/Create", "/TN", crate::APP_DISPLAY_NAME, "/TR", &startup_command()?,
        "/SC", "ONLOGON", "/RL", "HIGHEST", "/F",
    ])?;
    if !output.status.success() {
        return Err(AppError::Internal(format!("创建开机自启任务失败：{}", String::from_utf8_lossy(&output.stderr))));
    }
    let cleanup = || -> AppResult<()> {
        for name in OLD_NAMES { delete_task(name)?; }
        update_run(false, false)?;
        Ok(())
    };
    if let Err(err) = cleanup() {
        if !existed { let _ = delete_task(crate::APP_DISPLAY_NAME); }
        return Err(err);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutostartMode {
    Off,
    Normal,
    Admin,
}

fn read_autostart_mode() -> AppResult<AutostartMode> {
    Ok(if is_autostart_admin_enabled() {
        AutostartMode::Admin
    } else if is_autostart_enabled()? {
        AutostartMode::Normal
    } else {
        AutostartMode::Off
    })
}

#[tauri::command]
pub async fn get_autostart_mode() -> AppResult<AutostartMode> {
    tauri::async_runtime::spawn_blocking(read_autostart_mode)
        .await.map_err(|err| AppError::Internal(err.to_string()))?
}

// Admin registration creates the task before removing Run. In the other
// direction, prepare Run first so a failed change leaves a working startup.
fn switch_registration(
    mode: AutostartMode,
    run: bool,
    admin: bool,
    mut set_run: impl FnMut(bool) -> AppResult<()>,
    set_admin: impl FnOnce(bool) -> AppResult<()>,
) -> AppResult<()> {
    if mode == AutostartMode::Admin {
        return if admin { set_run(false) } else { set_admin(true) };
    }
    let want_run = mode == AutostartMode::Normal;
    if run != want_run {
        set_run(want_run)?;
    }
    if admin {
        if let Err(err) = set_admin(false) {
            if run != want_run { set_run(run)?; }
            return Err(err);
        }
    }
    Ok(())
}

pub(super) fn apply_autostart_mode(mode: AutostartMode) -> AppResult<()> {
    let run = is_autostart_enabled()?;
    let admin = is_autostart_admin_enabled();
    if (admin || mode == AutostartMode::Admin) && !check_is_admin() {
        return Err(AppError::Validation("autostart_requires_admin".into()));
    }
    switch_registration(mode, run, admin,
        |enabled| update_run(enabled, false).map_err(AppError::from),
        set_autostart_admin)
}

#[tauri::command]
pub async fn set_autostart_mode(app: AppHandle, mode: AutostartMode) -> AppResult<AutostartMode> {
    use crate::infrastructure::repository::settings_repo::SettingsRepository;
    static CHANGING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = CHANGING.try_lock().map_err(|_| AppError::Validation("autostart_busy".into()))?;
        if (mode == AutostartMode::Admin || is_autostart_admin_enabled()) && !check_is_admin() {
            super::startup_elevation::request(mode)?;
        } else {
            apply_autostart_mode(mode)?;
        }
        let actual = read_autostart_mode()?;
        if actual != mode {
            return Err(AppError::Internal("autostart_apply_failed".into()));
        }
        // Keep the legacy startup reconciliation flag in sync only after
        // Windows confirms the change. A declined UAC prompt leaves no intent.
        app.state::<crate::database::DbState>().settings_repo.set(
            "app.autostart_admin", if actual == AutostartMode::Admin { "true" } else { "false" }
        )?;
        Ok(actual)
    }).await.map_err(|err| AppError::Internal(err.to_string()))?
}

#[cfg(test)]
mod autostart_mode_tests {
    use super::{switch_registration, AutostartMode::*};
    use crate::error::AppError;
    use std::cell::Cell;

    #[test]
    fn startup_defaults_only_apply_to_the_installed_app() {
        let dir = std::path::Path::new(r"C:\Apps\Clipboard");
        assert!(super::installed_copy(dir, false, r#""C:\Apps\Clipboard""#));
        assert!(!super::installed_copy(dir, true, r"C:\Apps\Clipboard"));
        assert!(!super::installed_copy(dir, false, r"C:\Other\Clipboard"));
    }

    #[test]
    fn every_transition_selects_only_one_registration() {
        for (r, a) in [(false, false), (true, false), (false, true), (true, true)] {
            for mode in [Off, Normal, Admin] {
                let run = Cell::new(r);
                let admin = Cell::new(a);
                switch_registration(mode, r, a,
                    |enabled| { run.set(enabled); Ok(()) },
                    |enabled| {
                        if enabled { run.set(false); }
                        admin.set(enabled);
                        Ok(())
                    }).unwrap();
                assert_eq!((run.get(), admin.get()), (mode == Normal, mode == Admin));
            }
        }
    }

    #[test]
    fn failed_task_deletion_rolls_back_run_and_failed_run_keeps_task() {
        let mut writes = Vec::new();
        let fail = |_| Err(AppError::IO("mock".into()));
        assert!(switch_registration(Normal, false, true,
            |on| { writes.push(on); Ok(()) }, fail).is_err());
        assert_eq!(writes, [true, false]);
        assert!(switch_registration(Normal, false, true, fail, |_| panic!("deleted task")).is_err());
        assert!(switch_registration(Admin, true, false, |_| panic!("removed Run"), fail).is_err());
    }
}

// Don't turn a disabled task back on, or rewrite unrelated/custom tasks.
// schtasks /XML emits UTF-16 on some Windows versions.
fn task_xml(xml: &[u8]) -> String {
    if xml.starts_with(&[0xff, 0xfe]) || xml.get(1) == Some(&0) {
        String::from_utf16_lossy(&xml.chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(xml).into_owned()
    }.to_ascii_lowercase()
}

fn migratable_task(xml: &[u8]) -> bool {
    let text = task_xml(xml);
    text.contains("<logontrigger>") && !text.contains("<enabled>false</enabled>")
        && text.contains("--minimized")
}

#[cfg(test)]
mod startup_name_tests {
    use super::{legacy_target_is_ours, migratable_task};

    #[test]
    fn installed_upstream_copy_stays_independent() {
        let current = std::path::Path::new(r"C:\Apps\KongYe\空叶剪切板.exe");
        let upstream = r#""D:\Apps\WinPaste\winpaste-app.exe" --minimized"#;
        assert!(!legacy_target_is_ours(upstream, current, |_| false));
        assert!(legacy_target_is_ours(upstream, current, |_| true));
        assert!(legacy_target_is_ours(r"C:\Apps\KongYe\winpaste-app.exe", current, |_| false));
        assert!(legacy_target_is_ours(r"D:\Test\空叶剪贴板.exe", current, |_| false));
        assert!(!legacy_target_is_ours(r"%APPDATA%\winpaste-app.exe", current, |_| true));
    }

    #[test]
    fn disabled_admin_tasks_are_not_recreated() {
        let enabled = "<LogonTrigger><Enabled>true</Enabled></LogonTrigger><Arguments>--minimized</Arguments>";
        let wide = enabled.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert!(migratable_task(&wide));
        assert!(!migratable_task(enabled.replace("true", "false").as_bytes()));
    }
}

// Both downloads use the same executable. Only opt in to normal startup
// for the registered NSIS installation, never for an unpacked/portable copy.
fn installed_copy(dir: &std::path::Path, portable: bool, location: &str) -> bool {
    !portable && dir.as_os_str().eq_ignore_ascii_case(
        std::ffi::OsStr::new(location.trim_matches('"')),
    )
}

pub(crate) fn enable_default_startup() {
    use winreg::{enums::*, RegKey};
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    let portable = cfg!(feature = "portable") || dir.join("data").is_dir();
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", crate::APP_DISPLAY_NAME);
    let installed = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|root| {
        RegKey::predef(root).open_subkey(&key)
            .and_then(|key| key.get_value::<String, _>("InstallLocation"))
            .is_ok_and(|location| installed_copy(dir, portable, &location))
    });
    // Existing registrations (including an administrator task) take priority.
    // Do not run an elevation prompt as a side effect of initialization.
    if installed && matches!(read_autostart_mode(), Ok(AutostartMode::Off)) {
        if let Err(error) = update_run(true, false) {
            crate::error!("Could not enable normal startup: {error}");
        }
    }
}

pub(crate) fn reconcile_autostart(admin: Option<&str>) -> AppResult<()> {
    let elevated = check_is_admin();
    let current = task_exists(crate::APP_DISPLAY_NAME);
    let old = OLD_NAMES.into_iter().find(|name| task_exists(name));
    if current || old.is_some() {
        // A non-elevated launch can recognize a legacy task but must not
        // register a second startup path or trigger an elevation prompt.
        if !elevated { return Ok(()); }
        if admin == Some("false") {
            set_autostart_admin(false)?;
        } else if current {
            for name in OLD_NAMES { delete_task(name)?; }
            return update_run(false, false).map_err(AppError::from);
        } else if let Some(name) = old {
            let output = run_schtasks_silent(&["/Query", "/TN", name, "/XML"])?;
            if output.status.success() && migratable_task(&output.stdout) {
                set_autostart_admin(true)?;
            }
            return Ok(());
        }
    } else if elevated && admin == Some("true") {
        // The upstream app can share the old data directory. Its own task
        // is not permission to create a second startup for this installation.
        if OLD_NAMES.into_iter().any(|name| run_schtasks_silent(&["/Query", "/TN", name])
            .is_ok_and(|out| out.status.success())) { return Ok(()); }
        // The UI explicitly requested admin startup before restarting.
        return set_autostart_admin(true);
    }
    update_run(true, true)?;
    Ok(())
}

/// 读取安装程序语言选择（NSIS MUI_LANGDLL 写入 HKCU）。
/// 返回应用 locale：zh / tw / en；未安装或未选择时返回 None。
#[tauri::command]
pub fn get_installer_language() -> AppResult<Option<String>> {
    use winreg::enums::*;
    use winreg::RegKey;

    // NSIS 模板：MANUKEY = Software\<manufacturer>，MANUPRODUCTKEY = <MANUKEY>\<productName>
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    // Older installers derived their manufacturer from the app identifier.
    let raw = ["Mayleaves", "winpaste"].into_iter().find_map(|publisher| {
        std::iter::once(crate::APP_DISPLAY_NAME).chain(OLD_NAMES).find_map(|name| {
            let key = hkcu.open_subkey(format!(r"Software\{publisher}\{name}")).ok()?;
            key.get_value::<String, _>("Installer Language").ok()
        })
    });
    let Some(raw) = raw else {
        return Ok(None);
    };
    let langid: u32 = match raw.trim().parse() {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };

    Ok(match langid {
        2052 => Some("zh".to_string()),                       // 简体中文
        1028 | 3076 | 5124 | 4100 => Some("tw".to_string()),  // 繁体中文
        1033 => Some("en".to_string()),                       // 英语
        _ => None,
    })
}

#[tauri::command]
pub fn set_windows_clipboard_history(enabled: bool) -> AppResult<()> {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut needs_restart = false;

    if let Ok((key, _)) = hkcu.create_subkey("Software\\Microsoft\\Clipboard") {
        let value: u32 = if enabled { 1 } else { 0 };
        let _ = key.set_value("EnableClipboardHistory", &value);
        let _ = key.set_value("EnableCloudClipboard", &value);
    }
    
    if let Ok((adv_key, _)) = hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced") {
        let current_disabled: String = adv_key.get_value("DisabledHotkeys").unwrap_or_default();
        if current_disabled.to_uppercase().contains('V') {
            let new_val = current_disabled.to_uppercase().replace('V', "");
            if new_val.is_empty() { let _ = adv_key.delete_value("DisabledHotkeys"); }
            else { let _ = adv_key.set_value("DisabledHotkeys", &new_val); }
            needs_restart = true;
        }
    }

    if let Ok((policy_key, _)) = hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer") {
        if policy_key.get_value::<u32, _>("DisallowClipboardHistory").unwrap_or(0) != 0 {
            let _ = policy_key.delete_value("DisallowClipboardHistory");
            needs_restart = true;
        }
    }

    // Policy-based clipboard lock can also exist under Software\Policies\Microsoft\Windows\System.
    // Clear blocking values when restoring system Win+V behavior.
    if enabled {
        if let Ok((sys_policy, _)) = hkcu.create_subkey("Software\\Policies\\Microsoft\\Windows\\System") {
            if sys_policy.get_value::<u32, _>("AllowClipboardHistory").unwrap_or(1) == 0 {
                let _ = sys_policy.delete_value("AllowClipboardHistory");
                needs_restart = true;
            }
            if sys_policy.get_value::<u32, _>("AllowCrossDeviceClipboard").unwrap_or(1) == 0 {
                let _ = sys_policy.delete_value("AllowCrossDeviceClipboard");
                needs_restart = true;
            }
        }
    }
    
    if needs_restart { restart_explorer().ok(); }
    Ok(())
}

#[tauri::command]
pub fn get_windows_clipboard_history() -> AppResult<bool> {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    
    let v_disabled = match hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced") {
        Ok(key) => key.get_value::<String, _>("DisabledHotkeys").unwrap_or_default().to_uppercase().contains('V'),
        Err(_) => false,
    };
    let history_enabled = match hkcu.open_subkey("Software\\Microsoft\\Clipboard") {
        Ok(key) => key.get_value::<u32, _>("EnableClipboardHistory").unwrap_or(1) != 0,
        Err(_) => true,
    };
    Ok(history_enabled && !v_disabled)
}

#[tauri::command]
pub fn set_win_clipboard_disabled(_disabled: bool) -> AppResult<()> {
    set_windows_clipboard_history(!_disabled)
}

#[tauri::command]
pub fn trigger_registry_win_v_optimization(enable: bool) -> AppResult<bool> {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut changed = false;

    if let Ok((adv_key, _)) = hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced") {
        let current: String = adv_key.get_value("DisabledHotkeys").unwrap_or_default();
        if enable && !current.to_uppercase().contains('V') {
            let _ = adv_key.set_value("DisabledHotkeys", &format!("{}V", current));
            changed = true;
        } else if !enable && current.to_uppercase().contains('V') {
            let clean = current.to_uppercase().replace('V', "");
            if clean.is_empty() { let _ = adv_key.delete_value("DisabledHotkeys"); }
            else { let _ = adv_key.set_value("DisabledHotkeys", &clean); }
            changed = true;
        }
    }

    if let Ok((cb_key, _)) = hkcu.create_subkey("Software\\Microsoft\\Clipboard") {
        let val: u32 = if enable { 0 } else { 1 };
        let prev_history = cb_key.get_value::<u32, _>("EnableClipboardHistory").ok();
        let prev_cloud = cb_key.get_value::<u32, _>("EnableCloudClipboard").ok();
        let _ = cb_key.set_value("EnableClipboardHistory", &val);
        let _ = cb_key.set_value("EnableCloudClipboard", &val);
        if prev_history != Some(val) || prev_cloud != Some(val) {
            changed = true;
        }
    }

    // When disabling Win+V takeover, also clear policy-level lock that can keep Win+V unavailable
    // until a full reboot on some systems.
    if !enable {
        if let Ok((policy_key, _)) =
            hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer")
        {
            if policy_key
                .get_value::<u32, _>("DisallowClipboardHistory")
                .unwrap_or(0)
                != 0
            {
                let _ = policy_key.delete_value("DisallowClipboardHistory");
                changed = true;
            }
        }

        if let Ok((sys_policy, _)) = hkcu.create_subkey("Software\\Policies\\Microsoft\\Windows\\System")
        {
            if sys_policy
                .get_value::<u32, _>("AllowClipboardHistory")
                .unwrap_or(1)
                == 0
            {
                let _ = sys_policy.delete_value("AllowClipboardHistory");
                changed = true;
            }
            if sys_policy
                .get_value::<u32, _>("AllowCrossDeviceClipboard")
                .unwrap_or(1)
                == 0
            {
                let _ = sys_policy.delete_value("AllowCrossDeviceClipboard");
                changed = true;
            }
        }
    }
    Ok(changed)
}

#[tauri::command]
pub fn is_registry_win_v_optimized() -> AppResult<bool> {
    Ok(get_registry_win_v_optimized_status())
}

pub fn get_registry_win_v_optimized_status() -> bool {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced") {
        return key.get_value::<String, _>("DisabledHotkeys").unwrap_or_default().to_uppercase().contains('V');
    }
    false
}

#[tauri::command]
pub fn restart_explorer() -> AppResult<()> {
    use std::process::Command;
    use std::os::windows::process::CommandExt;
    let _ = Command::new("cmd").args(["/C", "taskkill /F /IM explorer.exe & start explorer.exe"]).creation_flags(0x08000000).spawn();
    Ok(())
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    EXIT_REQUESTED.store(true, Ordering::Relaxed);
    app.exit(0);
}

#[tauri::command]
pub fn relaunch(app: AppHandle) {
    EXIT_REQUESTED.store(true, Ordering::Relaxed);
    app.request_restart();
}

#[tauri::command]
pub fn restart_as_admin(app_handle: AppHandle) -> AppResult<()> {
    use std::env;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    // Get current executable path
    let exe_path = env::current_exe().map_err(AppError::from)?;

    // Convert to wide string
    let exe_wide: Vec<u16> = OsStr::new(&exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // "runas" verb for elevation
    let runas: Vec<u16> = OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let result = ShellExecuteW(
            None,
            PCWSTR::from_raw(runas.as_ptr()),
            PCWSTR::from_raw(exe_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );

        // ShellExecuteW returns > 32 on success
        if result.0 as usize <= 32 {
            return Err(AppError::Internal(
                "Failed to restart as administrator. User may have cancelled UAC prompt."
                    .to_string(),
            ));
        }
    }

    // Close current instance
    EXIT_REQUESTED.store(true, Ordering::Relaxed);
    app_handle.exit(0);

    Ok(())
}

#[tauri::command]
pub fn check_is_admin() -> bool {
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::Win32::Foundation::HANDLE;
    use std::ffi::c_void;

    unsafe {
        let mut token_handle = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token_handle).is_ok() {
            let mut elevation = TOKEN_ELEVATION::default();
            let mut return_length = 0;
            let success = GetTokenInformation(
                token_handle,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut c_void),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut return_length,
            );
            
            let _ = windows::Win32::Foundation::CloseHandle(token_handle);
            
            if success.is_ok() {
                return elevation.TokenIsElevated != 0;
            }
        }
    }
    false
}

#[tauri::command]
pub fn set_data_path(app_handle: AppHandle, new_path: String) -> AppResult<()> {
    let clean_path = new_path.trim().to_string();
    let new_data_path = std::path::Path::new(&clean_path);
    if !new_data_path.exists() {
        return Err(AppError::Validation("Directory does not exist".to_string()));
    }

    let old_path_buf = app_handle.state::<AppDataDir>().0.lock().unwrap().clone();

    // 1. Migrate data folders if they exist in the OLD path
    {
        for folder in ["attachments", "emoji_favorites"] {
            let old_folder = old_path_buf.join(folder);
            let new_folder = new_data_path.join(folder);

            if old_folder.exists() && old_folder.is_dir() {
                if let Err(_) = std::fs::rename(&old_folder, &new_folder) {
                    if let Err(copy_err) = copy_dir_recursive(&old_folder, &new_folder) {
                        return Err(AppError::Internal(format!("Failed to copy {}: {}", folder, copy_err)));
                    } else {
                        let _ = std::fs::remove_dir_all(&old_folder);
                    }
                }
            }
        }

        // 1.2 Migrate database files (main + WAL/SHM)
        let db_files = ["clipboard.db", "clipboard.db-wal", "clipboard.db-shm"];
        for name in db_files {
            let old_db = old_path_buf.join(name);
            if !old_db.exists() {
                continue;
            }
            let new_db = new_data_path.join(name);
            if new_db.exists() {
                // Avoid overwriting any existing DB in new path
                let backup = new_data_path.join(format!("{}.backup", name));
                if backup.exists() {
                    let _ = std::fs::remove_file(&backup);
                }
                let _ = std::fs::rename(&new_db, &backup);
            }
            if let Err(_) = std::fs::rename(&old_db, &new_db) {
                if let Err(copy_err) = std::fs::copy(&old_db, &new_db) {
                    return Err(AppError::Internal(format!("Failed to copy {}: {}", name, copy_err)));
                } else {
                    let _ = std::fs::remove_file(&old_db);
                }
            }
        }
    }

    // 1.3 Rewrite internal attachment paths inside DB (if DB exists in new path)
    let new_db_path = new_data_path.join("clipboard.db");
    if new_db_path.exists() {
        rewrite_attachment_paths_in_db(&new_db_path, &old_path_buf, new_data_path)?;
        rewrite_emoji_favorites_in_db(&new_db_path, &old_path_buf, new_data_path)?;
    }

    // 2. Save new path to a persistent config file
    let config_dir = app_handle.path().app_data_dir().map_err(AppError::from)?;
    if !config_dir.exists() {
        std::fs::create_dir_all(&config_dir).map_err(AppError::from)?;
    }

    let redirect_file = config_dir.join("datapath.txt");
    std::fs::write(&redirect_file, &clean_path).map_err(AppError::from)?;

    Ok(())
}

fn rewrite_attachment_paths_in_db(
    db_path: &std::path::Path,
    old_base: &std::path::Path,
    new_base: &std::path::Path,
) -> AppResult<()> {
    let old_attach = old_base.join("attachments");
    let new_attach = new_base.join("attachments");
    let old_prefix = old_attach.to_string_lossy().to_string();
    let new_prefix = new_attach.to_string_lossy().to_string();
    if old_prefix == new_prefix {
        return Ok(());
    }

    let old_prefix_slash = old_prefix.replace('\\', "/");
    let new_prefix_slash = new_prefix.replace('\\', "/");

    let conn = Connection::open(db_path).map_err(AppError::from)?;

    let mut stmt = conn
        .prepare("SELECT id, content, html_content FROM clipboard_history WHERE is_external = 1 OR html_content IS NOT NULL")
        .map_err(AppError::from)?;

    let rows = stmt
        .query_map([], |row| {
            let id: i64 = row.get(0)?;
            let content: String = row.get(1)?;
            let html_content: Option<String> = row.get(2)?;
            Ok((id, content, html_content))
        })
        .map_err(AppError::from)?;

    for row in rows {
        let (id, content_raw, html_raw) = row.map_err(AppError::from)?;
        let mut content_new: Option<String> = None;
        let mut html_new: Option<String> = None;

        if let Some(updated) = rewrite_content_path(
            &content_raw,
            &old_prefix,
            &new_prefix,
            &old_prefix_slash,
            &new_prefix_slash,
        ) {
            content_new = Some(updated);
        }

        if let Some(html) = html_raw.as_ref() {
            if let Some(updated) =
                rewrite_html_paths(html, &old_prefix, &new_prefix, &old_prefix_slash, &new_prefix_slash)
            {
                html_new = Some(updated);
            }
        }

        if content_new.is_some() || html_new.is_some() {
            let content_final = content_new.as_ref().unwrap_or(&content_raw);
            let html_final = match html_new.as_ref() {
                Some(v) => Some(v.as_str()),
                None => html_raw.as_deref(),
            };
            conn.execute(
                "UPDATE clipboard_history SET content = ?1, html_content = ?2 WHERE id = ?3",
                params![content_final, html_final, id],
            )
            .map_err(AppError::from)?;
        }
    }

    Ok(())
}

fn rewrite_emoji_favorites_in_db(
    db_path: &std::path::Path,
    old_base: &std::path::Path,
    new_base: &std::path::Path,
) -> AppResult<()> {
    let old_dir = old_base.join("emoji_favorites");
    let new_dir = new_base.join("emoji_favorites");
    let old_prefix = old_dir.to_string_lossy().to_string();
    let new_prefix = new_dir.to_string_lossy().to_string();
    if old_prefix == new_prefix {
        return Ok(());
    }

    let old_prefix_slash = old_prefix.replace('\\', "/");
    let new_prefix_slash = new_prefix.replace('\\', "/");

    let conn = Connection::open(db_path).map_err(AppError::from)?;
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'app.emoji_favorites'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(AppError::from)?;

    let Some(raw) = value else { return Ok(()); };
    let parsed: Vec<String> = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };

    let mut changed = false;
    let mut updated: Vec<String> = Vec::with_capacity(parsed.len());
    for path in parsed {
        let mut next = path.clone();
        if next.starts_with(&old_prefix) {
            next = format!("{}{}", new_prefix, &next[old_prefix.len()..]);
        } else if next.starts_with(&old_prefix_slash) {
            next = format!("{}{}", new_prefix_slash, &next[old_prefix_slash.len()..]);
        }
        if next != path { changed = true; }
        updated.push(next);
    }

    if changed {
        let serialized = serde_json::to_string(&updated).unwrap_or(raw);
        conn.execute(
            "UPDATE settings SET value = ?1 WHERE key = 'app.emoji_favorites'",
            params![serialized],
        )
        .map_err(AppError::from)?;
    }

    Ok(())
}

fn rewrite_content_path(
    value: &str,
    old_prefix: &str,
    new_prefix: &str,
    old_prefix_slash: &str,
    new_prefix_slash: &str,
) -> Option<String> {
    let replace_prefix = |v: &str| -> Option<String> {
        if v.starts_with(old_prefix) {
            return Some(format!("{}{}", new_prefix, &v[old_prefix.len()..]));
        }
        if v.starts_with(old_prefix_slash) {
            return Some(format!("{}{}", new_prefix_slash, &v[old_prefix_slash.len()..]));
        }
        None
    };

    if value.starts_with(ENCRYPT_PREFIX) {
        #[cfg(not(feature = "portable"))]
        {
            let plain = crate::database::encryption::decrypt_value(value)
                .unwrap_or_else(|| value.to_string());
            if let Some(updated_plain) = replace_prefix(&plain) {
                let encrypted = crate::database::encryption::encrypt_value(&updated_plain)
                    .unwrap_or(updated_plain);
                return Some(encrypted);
            }
        }
        return None;
    }

    replace_prefix(value)
}

fn rewrite_html_paths(
    value: &str,
    old_prefix: &str,
    new_prefix: &str,
    old_prefix_slash: &str,
    new_prefix_slash: &str,
) -> Option<String> {
    let replace_any = |v: &str| -> Option<String> {
        let mut updated = v.replace(old_prefix, new_prefix);
        updated = updated.replace(old_prefix_slash, new_prefix_slash);
        if updated == v { None } else { Some(updated) }
    };

    if value.starts_with(ENCRYPT_PREFIX) {
        #[cfg(not(feature = "portable"))]
        {
            let plain = crate::database::encryption::decrypt_value(value)
                .unwrap_or_else(|| value.to_string());
            if let Some(updated_plain) = replace_any(&plain) {
                let encrypted = crate::database::encryption::encrypt_value(&updated_plain)
                    .unwrap_or(updated_plain);
                return Some(encrypted);
            }
        }
        return None;
    }

    replace_any(value)
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if !dst.exists() {
        std::fs::create_dir_all(dst)?;
    }
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}
