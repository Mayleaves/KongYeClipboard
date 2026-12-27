//! A click-through popup draws a centered shadow directly below each panel.
//! Its transparent middle preserves native glass and WebView hit targets.
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
            MonitorFromRect, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
            BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetPropW, GetWindow, GetWindowRect, IsIconic, IsWindowVisible,
                RemovePropW, SetPropW, SetWindowPos, ShowWindow, UpdateLayeredWindow, GW_HWNDNEXT, SWP_NOACTIVATE,
                SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA,
                WM_DPICHANGED, WM_NCDESTROY, WM_WINDOWPOSCHANGED, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
};

const SHADOW_ID: usize = 0x4b59;
const LAYER: PCWSTR = w!("KongYeClipboard.Shadow");

// Only called on the host UI thread. The subclass stores an HWND, no borrowed
// state or locks held across re-entrant window messages.
pub(super) fn set_enabled(host: HWND, enabled: bool) {
    unsafe {
        let layer = HWND(GetPropW(host, LAYER).0);
        if !layer.is_invalid() {
            if enabled && GetPropW(layer, LAYER).0 == host.0 {
                sync(host, layer, false);
                return;
            }
            detach(host, layer);
        }
        if !enabled { return; }

        // Owned popups sit above their owner and can split a topmost pair when
        // re-pinning. Use a separate window directly below the panel instead.
        let Ok(layer) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None,
        ) else { return };
        if SetPropW(layer, LAYER, Some(HANDLE(host.0))).is_err()
            || SetPropW(host, LAYER, Some(HANDLE(layer.0))).is_err()
            || !SetWindowSubclass(host, Some(host_proc), SHADOW_ID, layer.0 as usize).as_bool()
        {
            let _ = RemovePropW(host, LAYER);
            let _ = RemovePropW(layer, LAYER);
            let _ = DestroyWindow(layer);
            return;
        }
        sync(host, layer, true);
    }
}

unsafe fn detach(host: HWND, layer: HWND) {
    let _ = RemoveWindowSubclass(host, Some(host_proc), SHADOW_ID);
    let _ = RemovePropW(host, LAYER);
    if GetPropW(layer, LAYER).0 == host.0 {
        let _ = RemovePropW(layer, LAYER);
        let _ = DestroyWindow(layer);
    }
}

unsafe extern "system" fn host_proc(
    host: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, data: usize,
) -> LRESULT {
    let layer = HWND(data as _);
    if msg == WM_NCDESTROY {
        detach(host, layer);
    } else if matches!(msg, WM_WINDOWPOSCHANGED | WM_DPICHANGED) {
        if GetPropW(layer, LAYER).0 == host.0 {
            sync(host, layer, msg == WM_DPICHANGED);
        }
    }
    DefSubclassProc(host, msg, wp, lp)
}

// Edge docking leaves just a three-pixel strip on the monitor. Do not turn
// that strip into a visible band of shadow.
fn is_strip(rect: &RECT) -> bool {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() { return false; }
    }
    let screen = info.rcMonitor;
    rect.right.min(screen.right) - rect.left.max(screen.left) <= 3
        || rect.bottom.min(screen.bottom) - rect.top.max(screen.top) <= 3
}

fn sync(host: HWND, layer: HWND, force: bool) {
    unsafe {
        let mut r = RECT::default();
        if !IsWindowVisible(host).as_bool() || IsIconic(host).as_bool()
            || GetWindowRect(host, &mut r).is_err() || is_strip(&r)
        {
            let _ = ShowWindow(layer, SW_HIDE);
            return;
        }
        let dpi = GetDpiForWindow(host).clamp(96, 768) as i32;
        let pad = (14 * dpi + 48) / 96;
        let pos = POINT { x: r.left - pad, y: r.top - pad };
        let size = SIZE { cx: r.right - r.left + 2 * pad, cy: r.bottom - r.top + 2 * pad };
        let mut old = RECT::default();
        if force || GetWindowRect(layer, &mut old).is_err()
            || old.right - old.left != size.cx || old.bottom - old.top != size.cy
        {
            let radius = if windows_version::OsVersion::current().build >= 22000 {
                super::window_frame::corner_radius(dpi as u32)
            } else { 0 };
            if !render(layer, pos, size, pad, radius) {
                let _ = ShowWindow(layer, SW_HIDE);
                return;
            }
        } else if old.left == pos.x && old.top == pos.y && IsWindowVisible(layer).as_bool()
            && GetWindow(host, GW_HWNDNEXT).ok() == Some(layer)
        {
            return;
        }
        // Moving a window only repositions the surface already held by Windows.
        let _ = SetWindowPos(layer, Some(host), pos.x, pos.y, 0, 0,
            SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

fn render(layer: HWND, pos: POINT, size: SIZE, pad: i32, radius: i32) -> bool {
    let area = i64::from(size.cx) * i64::from(size.cy);
    if size.cx <= 2 * pad || size.cy <= 2 * pad || area > 24 * 1024 * 1024 { return false; }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else { return false };
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() || bits.is_null() {
            if !dc.is_invalid() { let _ = DeleteDC(dc); }
            let _ = DeleteObject(bitmap.into());
            return false;
        }
        let data = bits.cast::<u32>();
        data.write_bytes(0, area as usize);
        paint(std::slice::from_raw_parts_mut(data, area as usize), size.cx as usize, pad as usize, radius);
        let previous = SelectObject(dc, bitmap.into());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let ok = UpdateLayeredWindow(
            layer, None, Some(&pos), Some(&size), Some(dc), Some(&POINT::default()),
            COLORREF(0), Some(&blend), ULW_ALPHA,
        ).is_ok();
        let _ = SelectObject(dc, previous);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        ok
    }
}

// Mirror one quadrant exactly. A single distance curve keeps all four edges
// equally dark and avoids double-darkening the corners.
fn paint(pixels: &mut [u32], width: usize, pad: usize, radius: i32) {
    let height = pixels.len() / width;
    let radius = (radius as usize).min(width.min(height) / 2 - pad);
    let band = pad + radius;
    for y in 0..height.div_ceil(2) {
        let end = if y < band { width.div_ceil(2) } else { band };
        let dy = (band as f32 - y as f32 - 0.5).max(0.0);
        for x in 0..end {
            let dx = (band as f32 - x as f32 - 0.5).max(0.0);
            let distance = (dx * dx + dy * dy).sqrt() - radius as f32;
            if distance <= 0.0 || distance >= pad as f32 { continue; }
            let t = 1.0 - distance / pad as f32;
            let pixel = ((48.0 * t * t).round() as u32) << 24;
            let i = y * width + x;
            let j = y * width + width - 1 - x;
            pixels[i] = pixel;
            pixels[j] = pixel;
            pixels[pixels.len() - 1 - i] = pixel;
            pixels[pixels.len() - 1 - j] = pixel;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_is_symmetric_and_clear_inside_the_window() {
        for (w, h, pad, radius) in [(317, 176, 14, 8), (760, 421, 21, 12), (250, 202, 14, 0)] {
            let width = w + pad * 2;
            let height = h + pad * 2;
            let mut pixels = vec![0; width * height];
            paint(&mut pixels, width, pad, radius);
            let at = |x: usize, y: usize| pixels[y * width + x];
            for y in 0..height {
                for x in 0..width {
                    assert_eq!(at(x, y), at(width - 1 - x, y));
                    assert_eq!(at(x, y), at(x, height - 1 - y));
                }
            }
            for k in 0..pad {
                assert_eq!(at(k, height / 2), at(width / 2, k));
                if k != 0 { assert!(at(k, height / 2) >= at(k - 1, height / 2)); }
            }
            assert!(at(pad - 1, height / 2) > 0);
            assert_eq!(at(pad, height / 2), 0);
            assert_eq!(at(width / 2, height / 2), 0);
            assert_eq!(at(0, 0), 0);
        }
    }
}
