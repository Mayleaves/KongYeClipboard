//! One user-approved startup change, before Tauri's single-instance check.
use super::system_cmd::{apply_autostart_mode, check_is_admin, AutostartMode};
use crate::error::{AppError, AppResult};
use std::ffi::OsString;
use std::mem::size_of;
use windows::core::{w, Owned, HSTRING, PCWSTR, PWSTR};
use windows::Win32::{
    Foundation::{ERROR_CANCELLED, HANDLE, HLOCAL, WAIT_OBJECT_0},
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser,
        SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER,
    },
    System::{
        Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        Threading::{
            GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject, INFINITE,
        },
    },
    UI::{
        Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
        WindowsAndMessaging::SW_HIDE,
    },
};

const FLAG: &str = "--apply-autostart-mode";
const REJECTED: i32 = 2;

fn user_sid() -> windows::core::Result<String> {
    // TokenUser returns the header and its variable-sized SID in a single buffer.
    #[repr(C)]
    struct UserInfo {
        token: TOKEN_USER,
        sid: [u8; SECURITY_MAX_SID_SIZE as usize],
    }
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let mut info = std::mem::MaybeUninit::<UserInfo>::uninit();
        let mut len = 0;
        GetTokenInformation(
            *token, TokenUser, Some(info.as_mut_ptr().cast()), size_of::<UserInfo>() as u32, &mut len,
        )?;
        // Only the header is initialized in full. Do not move the inline SID.
        let mut sid = PWSTR::null();
        ConvertSidToStringSidW((*info.as_ptr()).token.User.Sid, &mut sid)?;
        let _allocation = Owned::new(HLOCAL(sid.0.cast()));
        Ok(String::from_utf16_lossy(sid.as_wide()))
    }
}

fn parse(args: &[OsString], current_user: &str) -> Option<AutostartMode> {
    let [mode, user] = args else { return None };
    if user.to_str()? != current_user { return None; }
    match mode.to_str()? {
        "off" => Some(AutostartMode::Off),
        "normal" => Some(AutostartMode::Normal),
        "admin" => Some(AutostartMode::Admin),
        _ => None,
    }
}

pub(crate) fn handle_args() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != FLAG { return None; }
    if !check_is_admin() { return Some(REJECTED); }
    // A different account in the UAC dialog would change the wrong user's HKCU.
    let Ok(user) = user_sid() else { return Some(REJECTED) };
    let Some(mode) = parse(&args.collect::<Vec<_>>(), &user) else { return Some(REJECTED) };
    Some(if apply_autostart_mode(mode).is_ok() { 0 } else { 1 })
}

fn windows_error(error: windows::core::Error) -> AppError {
    if error.code() == ERROR_CANCELLED.to_hresult() {
        AppError::Validation("autostart_cancelled".into())
    } else {
        AppError::Internal(error.to_string())
    }
}

// Called on a blocking worker. Only the helper runs with elevated permissions.
pub(super) fn request(mode: AutostartMode) -> AppResult<()> {
    let mode = match mode {
        AutostartMode::Off => "off",
        AutostartMode::Normal => "normal",
        AutostartMode::Admin => "admin",
    };
    let user = user_sid().map_err(windows_error)?;
    let file = HSTRING::from(std::env::current_exe()?.as_path());
    let args = HSTRING::from(format!("{FLAG} {mode} {user}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let mut code = 0;
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = ShellExecuteExW(&mut info);
        if com.is_ok() { CoUninitialize(); }
        result.map_err(windows_error)?;
        let process = Owned::new(info.hProcess);
        if process.is_invalid() || WaitForSingleObject(*process, INFINITE) != WAIT_OBJECT_0 {
            return Err(AppError::Internal("autostart_wait_failed".into()));
        }
        GetExitCodeProcess(*process, &mut code).map_err(windows_error)?;
    }
    match code {
        0 => Ok(()),
        2 => Err(AppError::Validation("autostart_account_mismatch".into())),
        _ => Err(AppError::Internal("autostart_apply_failed".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_consent_is_not_an_apply_failure() {
        assert!(matches!(windows_error(ERROR_CANCELLED.into()),
            AppError::Validation(code) if code == "autostart_cancelled"));
    }

    #[test]
    fn requires_known_mode_and_same_user_without_extra_arguments() {
        let parse_args = |args: &[&str]| {
            parse(&args.iter().copied().map(OsString::from).collect::<Vec<_>>(), "S-1-5-21")
        };
        assert!(matches!(parse_args(&["off", "S-1-5-21"]), Some(AutostartMode::Off)));
        assert!(matches!(parse_args(&["normal", "S-1-5-21"]), Some(AutostartMode::Normal)));
        assert!(matches!(parse_args(&["admin", "S-1-5-21"]), Some(AutostartMode::Admin)));
        assert!(parse_args(&["admin", "S-1-5-22"]).is_none());
        assert!(parse_args(&["unknown", "S-1-5-21"]).is_none());
        assert!(parse_args(&["admin"]).is_none());
        assert!(parse_args(&["normal", "S-1-5-21", "extra"]).is_none());
    }
}
