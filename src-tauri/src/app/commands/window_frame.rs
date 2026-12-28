//! Keep the main panel and hover preview frameless without changing their
//! client size or the WebView's resize hit targets.
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{
            DwmGetWindowAttribute, DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
            DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
        },
        Gdi::{
            CreateRectRgn, DeleteObject, EqualRgn, ExtCreateRegion, GetWindowRgn, SetWindowRgn,
            HRGN, RDH_RECTANGLES, RGNDATAHEADER,
        },
    },
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{GetWindowRect, IsIconic},
    },
};

pub(super) fn apply(hwnd: HWND, build: u32, enabled: bool) {
    // Always suppress the asymmetric DWM shadow. The WebView draws the thin
    // border independently of the optional, centered shadow.
    super::window_shadow::set_enabled(hwnd, enabled);
    let policy = DWMNCRP_DISABLED;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            std::ptr::from_ref(&policy).cast(),
            std::mem::size_of_val(&policy) as u32,
        );
        if build < 22000 { return; }

        // On Windows 11 requesting DWM round corners also restores the drop
        // shadow, even with non-client rendering disabled. Clip our own corners.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&DWMWA_COLOR_NONE).cast(),
            std::mem::size_of_val(&DWMWA_COLOR_NONE) as u32,
        );
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corner).cast(),
            std::mem::size_of_val(&corner) as u32,
        );
        round_region(hwnd);
    }
}

pub(crate) fn resized(window: &tauri::Window) {
    if !matches!(window.label(), "main" | crate::app::window_manager::COMPACT_PREVIEW_LABEL) {
        return;
    }
    let Ok(handle) = window.hwnd() else { return };
    let hwnd = HWND(handle.0);
    super::window_glass::resized(window.label(), hwnd);
    let mut corner = DWMWCP_ROUND;
    unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_mut(&mut corner).cast(),
            std::mem::size_of_val(&corner) as u32,
        ).is_ok()
            && corner == DWMWCP_DONOTROUND
        {
            round_region(hwnd);
        }
    }
}

// --radius-window is 8 CSS px. Use the same physical radius for the window
// region and the shadow on every display, up to the 800% scale limit.
const MAX_RADIUS: usize = 8 * 8;

pub(super) fn corner_radius(dpi: u32) -> i32 {
    ((8 * dpi.clamp(96, 768) + 48) / 96) as i32
}

// RGNDATA uses a variable-length array of RECTs immediately after its header.
#[repr(C)]
struct RoundedRegion {
    header: RGNDATAHEADER,
    bands: [RECT; 2 * MAX_RADIUS + 1],
}

fn rounded_region(w: i32, h: i32, dpi: u32) -> HRGN {
    let radius = corner_radius(dpi).min(w / 2).min(h / 2);
    let mut data = RoundedRegion {
        header: RGNDATAHEADER {
            dwSize: std::mem::size_of::<RGNDATAHEADER>() as u32,
            iType: RDH_RECTANGLES,
            rcBound: RECT { left: 0, top: 0, right: w, bottom: h },
            ..Default::default()
        },
        bands: [RECT::default(); 2 * MAX_RADIUS + 1],
    };
    let mut count = 0usize;

    // GDI's round-rect rasterizer cuts through WebView2's antialiased stroke.
    // Keep every pixel touched by the arc. At the inner edge of each pixel
    // row, round the circle's intersection outwards. Mirror the top bands
    // exactly, using exclusive right and bottom coordinates throughout.
    let mut y = 0;
    while y < radius {
        let dy = radius - y - 1;
        let inset = radius - f64::from(radius * radius - dy * dy).sqrt().ceil() as i32;
        if inset == 0 { break; }
        if count > 0 && data.bands[count - 1].left == inset {
            data.bands[count - 1].bottom = y + 1;
        } else {
            data.bands[count] = RECT { left: inset, top: y, right: w - inset, bottom: y + 1 };
            count += 1;
        }
        y += 1;
    }
    data.bands[count] = RECT { left: 0, top: y, right: w, bottom: h - y };
    for i in 0..count {
        let band = data.bands[i];
        data.bands[2 * count - i] = RECT { top: h - band.bottom, bottom: h - band.top, ..band };
    }
    data.header.nCount = (2 * count + 1) as u32;
    data.header.nRgnSize = data.header.nCount * std::mem::size_of::<RECT>() as u32;
    // The header and the populated prefix are contiguous and live for the call.
    let bytes = data.header.dwSize + data.header.nRgnSize;
    unsafe { ExtCreateRegion(None, bytes, std::ptr::from_ref(&data).cast()) }
}

fn round_region(hwnd: HWND) {
    unsafe {
        let mut rect = RECT::default();
        if IsIconic(hwnd).as_bool() || GetWindowRect(hwnd, &mut rect).is_err() { return; }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w < 2 || h < 2 { return; }
        let next = rounded_region(w, h, GetDpiForWindow(hwnd));
        if next.is_invalid() { return; }
        // SetWindowRgn can itself send a resize notification.
        let old = CreateRectRgn(0, 0, 0, 0);
        let unchanged = !old.is_invalid()
            && GetWindowRgn(hwnd, old).0 != 0
            && EqualRgn(old, next).as_bool();
        if !old.is_invalid() { let _ = DeleteObject(old.into()); }
        // Windows takes ownership only when SetWindowRgn succeeds.
        if unchanged || SetWindowRgn(hwnd, Some(next), true) == 0 {
            let _ = DeleteObject(next.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::PtInRegion;

    #[test]
    fn keeps_the_antialiased_edge_on_all_four_corners() {
        let (w, h) = (506, 992);
        unsafe {
            let region = rounded_region(w, h, 144);
            assert!(!region.is_invalid());
            for (y, left) in [7, 5, 4, 3, 2, 1, 1, 0, 0, 0, 0, 0].into_iter().enumerate() {
                for row in [y as i32, h - 1 - y as i32] {
                    for x in [left, w - 1 - left] {
                        assert!(PtInRegion(region, x, row).as_bool());
                    }
                    for x in [left - 1, w - left] {
                        assert!(!PtInRegion(region, x, row).as_bool());
                    }
                }
            }
            let _ = DeleteObject(region.into());
        }
    }

    #[test]
    fn rounded_regions_keep_client_bounds_at_different_scales() {
        use windows::Win32::Graphics::Gdi::GetRgnBox;
        for dpi in [96, 120, 144, 168, 192, 240, 288, 768] {
            for (w, h) in [(2, 2), (317, 159), (506, 992), (1139, 989)] {
                unsafe {
                    let region = rounded_region(w, h, dpi);
                    assert!(!region.is_invalid());
                    let mut bounds = RECT::default();
                    let _ = GetRgnBox(region, &mut bounds);
                    assert_eq!(bounds, RECT { left: 0, top: 0, right: w, bottom: h });
                    let _ = DeleteObject(region.into());
                }
            }
        }
    }
}
