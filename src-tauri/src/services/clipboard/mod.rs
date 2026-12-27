mod pipeline;
mod utils;
mod link_cleanup;
mod pdf_lines;

pub use crate::database::DbState;
use crate::app_state::SettingsState;
use arboard::Clipboard;
use image::ImageEncoder;
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use base64::Engine;

use crate::domain::rich_image::attach_rich_image_fallback;
use utils::*;

const DEFAULT_CLIPBOARD_SETTLE_DELAY_MS: u64 = 100;
const SNIPPING_TOOL_SETTLE_DELAY_MS: u64 = 1200;

fn should_capture_sequence(current: u32, previous: u32, own_write: Option<u32>) -> bool {
    current != previous && own_write != Some(current)
}

fn settle_delay_ms(sequential: bool, snipping_tool: bool) -> u64 {
    // Windows only gives us the latest clipboard. Waiting here can lose
    // all but the final item in a burst of copies.
    if sequential { 0 } else if snipping_tool {
        SNIPPING_TOOL_SETTLE_DELAY_MS
    } else {
        DEFAULT_CLIPBOARD_SETTLE_DELAY_MS
    }
}

fn should_capture_file_entries(capture_files_enabled: bool) -> bool {
    capture_files_enabled
}

fn is_pdf_source(app: &str, title: impl FnOnce() -> Option<String>) -> bool {
    match app.to_ascii_lowercase().as_str() {
        "acrord32.exe" | "acrord64.exe" | "acrobat.exe" | "foxitreader.exe"
        | "foxitpdfreader.exe" | "foxitpdfeditor.exe" | "foxitphantompdf.exe"
        | "pdfxedit.exe" | "pdfxcview.exe" | "wpspdf.exe" | "wpspdfreader.exe"
        | "pdfgear.exe" | "pdfgeareditor.exe" | "pdfelement.exe" | "pdfedit.exe"
        | "drawboardpdf.exe" | "xodo.exe" | "mupdf.exe" | "mupdf-gl.exe" => true,
        // Browsers and multi-format readers also handle ordinary documents.
        // A PDF suffix is useful here, but a generic tab title is not enough.
        "msedge.exe" | "chrome.exe" | "firefox.exe" | "brave.exe" | "vivaldi.exe"
        | "opera.exe" | "360se.exe" | "360chrome.exe" | "qqbrowser.exe" | "arc.exe"
        | "wps.exe" | "wpsoffice.exe" | "kdocs.exe" | "zotero.exe" | "sumatrapdf.exe"
        | "okular.exe" | "obsidian.exe" => {
            let Some(title) = title() else { return false };
            title.to_ascii_lowercase().split_once(".pdf").is_some_and(|(_, suffix)| {
                suffix.is_empty() || suffix.trim_start().starts_with(['-', '–', '—', '|', '·', '(', '（', '[', '•'])
            })
        }
        _ => false,
    }
}

fn transform_copy(text: &str, clean_link: bool, merge_pdf: bool, source: &str,
                  title: impl FnOnce() -> Option<String>) -> Option<String> {
    if clean_link {
        if let Some(link) = link_cleanup::clean_link(text) { return Some(link); }
    }
    if merge_pdf && text.trim().contains(['\r', '\n']) && is_pdf_source(source, title) {
        return pdf_lines::merge_pdf_lines(text);
    }
    None
}

fn is_snipping_tool_source(
    source_snapshot: &crate::infrastructure::windows_api::window_tracker::ActiveAppInfo,
) -> bool {
    let app_name = source_snapshot.app_name.to_ascii_lowercase();
    let process_path = source_snapshot
        .process_path
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();

    [
        "snippingtool.exe",
        "snipping tool",
        "screenclippinghost.exe",
        "screen clipping host",
        "screensketch.exe",
        "screen sketch",
        "snipandsketch",
        "snip & sketch",
    ]
    .iter()
    .any(|needle| app_name.contains(needle) || process_path.contains(needle))
}

fn read_clipboard_text_once(
    clipboard: &mut Clipboard,
    cache: &mut Option<Option<String>>,
) -> Option<String> {
    if let Some(value) = cache.as_ref() {
        return value.clone();
    }

    let value = clipboard.get_text().ok();
    *cache = Some(value.clone());
    value
}

fn read_clipboard_image_once(
    cache: &mut Option<Option<crate::infrastructure::windows_api::win_clipboard::ImageData>>,
) -> Option<crate::infrastructure::windows_api::win_clipboard::ImageData> {
    if let Some(value) = cache.as_ref() {
        return value.clone();
    }

    let value = unsafe { crate::infrastructure::windows_api::win_clipboard::get_clipboard_image() };
    *cache = Some(value.clone());
    value
}

fn read_clipboard_html_once(cache: &mut Option<Option<Vec<u8>>>) -> Option<Vec<u8>> {
    if let Some(value) = cache.as_ref() {
        return value.clone();
    }

    let value = unsafe { crate::infrastructure::windows_api::win_clipboard::get_clipboard_raw_format("HTML Format") };
    *cache = Some(value.clone());
    value
}

fn clipboard_image_fallback_data_url() -> Option<String> {
    for _ in 0..3 {
        unsafe {
            // Some sources (e.g. Office apps) may provide PNG/JPEG custom formats.
            for name in ["PNG", "image/png", "JFIF", "JPEG", "image/jpeg"] {
                if let Some(raw) = crate::infrastructure::windows_api::win_clipboard::get_clipboard_raw_format(name) {
                    if let Ok(img) = image::load_from_memory(&raw) {
                        let mut bytes: Vec<u8> = Vec::new();
                        let mut cursor = std::io::Cursor::new(&mut bytes);
                        if img.write_to(&mut cursor, image::ImageFormat::Png).is_ok() {
                            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                            return Some(format!("data:image/png;base64,{}", b64));
                        }
                    }
                }
            }

            // Fallback to CF_DIB/CF_DIBV5 decode.
            if let Some(image) = crate::infrastructure::windows_api::win_clipboard::get_clipboard_image() {
                if let Some(img_buf) =
                    image::RgbaImage::from_raw(image.width as u32, image.height as u32, image.bytes)
                {
                    let mut bytes: Vec<u8> = Vec::new();
                    let mut cursor = std::io::Cursor::new(&mut bytes);
                    if img_buf.write_to(&mut cursor, image::ImageFormat::Png).is_ok() {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                        return Some(format!("data:image/png;base64,{}", b64));
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(35));
    }

    None
}

pub fn start_clipboard_monitor(app_handle: AppHandle) {
    use std::sync::{Arc, Mutex};

    // Initial state for deduplication and self-copy detection
    let mut last_text = String::new();
    let last_seq = crate::infrastructure::windows_api::win_clipboard::get_clipboard_sequence_number();
    let mut last_image_hash = 0u64;

    // We can initialize these with current content to avoid capturing on startup
    if let Ok(mut cb) = Clipboard::new() {
        last_text = cb.get_text().unwrap_or_default();
        last_image_hash = unsafe {
            if let Some(image) = crate::infrastructure::windows_api::win_clipboard::get_clipboard_image() {
                let mut hash = image.bytes.len() as u64;
                if !image.bytes.is_empty() {
                    hash = hash
                        .wrapping_add(image.bytes[0] as u64)
                        .wrapping_add(image.bytes[image.bytes.len() / 2] as u64)
                        .wrapping_add(image.bytes[image.bytes.len() - 1] as u64);
                }
                hash
            } else {
                0u64
            }
        };
    }

    struct MonitorState {
        last_text: String,
        last_seq: u32,
        last_image_hash: u64,
        last_content_hash: u64,
        last_process_time: u64,
    }

    let state = Arc::new(Mutex::new(MonitorState {
        last_text,
        last_seq,
        last_image_hash,
        last_content_hash: 0,
        last_process_time: 0,
    }));

    let app_clone = app_handle.clone();
    let state_lock = state.clone();

    // Start the native Windows listener
    crate::services::clipboard_listener::listen_clipboard(Arc::new(move |listener| {
        let app = app_clone.clone();
        let mut monitor_state = state_lock.lock().unwrap();

        // 1. Check for pause
        if crate::CLIPBOARD_MONITOR_PAUSED.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }

        // 2. Sequence check (De-bounce Windows firing multiple events for one copy)
        let settings = app.state::<SettingsState>();
        let sequential = settings.sequential_mode.load(Ordering::Relaxed);
        let clean_link = settings.clean_link_tracking.load(Ordering::Relaxed);
        let merge_pdf = settings.merge_pdf_lines.load(Ordering::Relaxed);
        // In sequential mode two user copies with identical bytes must
        // enqueue twice. Suppress only the exact sequence we wrote. Normal
        // mode retains the existing source-specific hash checks below.
        let (current_seq, own_write) = if sequential || clean_link || merge_pdf {
            crate::services::clipboard_ops::clipboard_sequences()
        } else {
            (crate::infrastructure::windows_api::win_clipboard::get_clipboard_sequence_number(), None)
        };
        let previous_seq = std::mem::replace(&mut monitor_state.last_seq, current_seq);
        if !should_capture_sequence(current_seq, previous_seq, own_write) {
            return;
        }
        let source_snapshot = crate::infrastructure::windows_api::window_tracker::get_clipboard_source_app_info();
        let snipping = is_snipping_tool_source(&source_snapshot);
        let mut cached_text = None;
        let mut transformed_text = None;

        // Run before the ordinary settle delay and hash debounce: a second
        // copy of the same dirty link still needs to become clean for Ctrl+V.
        // The replacement rechecks both the bytes and sequence under the
        // clipboard lock. Consume only a successful replacement here so files,
        // bitmaps, unsupported formats and failed reads use normal capture.
        #[cfg(target_os = "windows")]
        if !snipping && (clean_link || merge_pdf) {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
            const CF_UNICODETEXT: u32 = 13;
            if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok() } {
                let text = Clipboard::new().ok().and_then(|mut cb| cb.get_text().ok());
                if let Some(original) = text {
                    let source = &source_snapshot.app_name;
                    let cleaned = transform_copy(&original, clean_link, merge_pdf, source, || {
                        crate::infrastructure::windows_api::window_tracker::source_window_title(source)
                    });
                    if let Some(cleaned) = cleaned {
                        let replacement = crate::services::clipboard_ops::replace_copied_text(
                            HWND(listener as *mut _), current_seq, &original, &cleaned,
                        );
                        if let Some(sequence) = replacement {
                            monitor_state.last_seq = sequence;
                            monitor_state.last_text = cleaned.clone();
                            monitor_state.last_content_hash = 0;
                            process_new_entry(&app, ClipboardData::Text(cleaned), None, Some(source_snapshot));
                            return;
                        }
                        if current_seq != crate::infrastructure::windows_api::win_clipboard::get_clipboard_sequence_number() {
                            return;
                        }
                        // An app-specific clipboard format may prevent replacing
                        // the system clipboard. Only use the cleaned version if
                        // the existing capture logic also chooses text.
                        transformed_text = Some(cleaned);
                    }
                    cached_text = Some(Some(original));
                }
            }
        }

        // Give source apps time to finish writing clipboard payloads before we start
        // probing formats. Snipping Tool needs a longer quiet period or its save
        // pipeline may race with clipboard-manager reads.
        let delay = settle_delay_ms(sequential, snipping);
        if delay != 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay));
        }
        // A pending notification must never read a newer paste as if it
        // were the original copy. Its own notification will follow.
        let check_sequence = sequential || cached_text.is_some();
        let still_current = || !check_sequence
            || current_seq == crate::infrastructure::windows_api::win_clipboard::get_clipboard_sequence_number();
        if !still_current() { return; }

        // Initialize clipboard for this thread
        let mut clipboard = match Clipboard::new() {
            Ok(cb) => cb,
            Err(_) => return,
        };

        let mut cached_image: Option<Option<crate::infrastructure::windows_api::win_clipboard::ImageData>> = None;
        let mut cached_html: Option<Option<Vec<u8>>> = None;

        // 3. Content-based deduplication with time window (for Chrome address bar, etc.)
        // Some apps trigger multiple clipboard updates with different sequence numbers
        // but identical content within a short time window
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        
        // Calculate hash of current clipboard content
        let current_content_hash = if sequential { 0 } else {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();

            // Hash text content if available
            if let Some(text) = read_clipboard_text_once(&mut clipboard, &mut cached_text) {
                text.hash(&mut hasher);
            }

            // Also consider image hash if present
            if let Some(image) = read_clipboard_image_once(&mut cached_image) {
                image.bytes.hash(&mut hasher);
            }

            // 富文本捕获开启时，把 HTML 也纳入哈希：
            // 同一段文字、不同格式（加粗/颜色/链接）在 500ms 窗口内
            // 连续复制时不应被去重误杀（修复“带格式文本漏捕”）。
            let rich_text_enabled = app
                .state::<SettingsState>()
                .capture_rich_text
                .load(Ordering::Relaxed);
            if rich_text_enabled {
                if let Some(html) = read_clipboard_html_once(&mut cached_html) {
                    html.hash(&mut hasher);
                }
            }

            hasher.finish()
        };
        
        // If content is identical to last processed content within 500ms window, skip
        if current_content_hash == monitor_state.last_content_hash 
            && current_content_hash != 0
            && now.saturating_sub(monitor_state.last_process_time) < 500 {
            return;
        }
        
        monitor_state.last_content_hash = current_content_hash;
        monitor_state.last_process_time = now;

        let mut handled = false;

        // --- Core processing logic (same as before) ---

        // 1. Check Files
        unsafe {
            if let Some(files) = crate::infrastructure::windows_api::win_clipboard::get_clipboard_files() {
                if !still_current() { return; }
                let content = files.join("\n");
                if !content.is_empty() {
                    let is_new = sequential || content != monitor_state.last_text;
                    let mut should_process = is_new;
                    if !is_new {
                        if let Some(db_state) = app.try_state::<DbState>() {
                            if let Ok(conn) = db_state.conn.lock() {
                                if let Ok(None) = db_state.repo.find_by_content_with_conn(&conn, &content, None) {
                                    should_process = true;
                                }
                            }
                        }
                    }

                    if should_process {
                        let normalized = content.trim().replace("\r\n", "\n");
                        let mut hasher = std::collections::hash_map::DefaultHasher::new();
                        use std::hash::{Hash, Hasher};
                        normalized.hash(&mut hasher);
                        let current_hash = hasher.finish();

                        let last_app_hash = crate::LAST_APP_SET_HASH.load(Ordering::SeqCst);
                        let last_app_hash_alt = crate::LAST_APP_SET_HASH_ALT.load(Ordering::SeqCst);
                        let last_app_time = crate::LAST_APP_SET_TIMESTAMP.load(Ordering::SeqCst);
                        let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

                        if !sequential && (last_app_hash != 0 && (last_app_hash == current_hash || last_app_hash_alt == current_hash)) && (now_secs - last_app_time) < 10 {
                            crate::LAST_APP_SET_HASH.store(0, Ordering::SeqCst);
                            crate::LAST_APP_SET_HASH_ALT.store(0, Ordering::SeqCst);
                        } else {
                            crate::LAST_APP_SET_HASH.store(0, Ordering::SeqCst);
                            crate::LAST_APP_SET_HASH_ALT.store(0, Ordering::SeqCst);
                            monitor_state.last_text = content.clone();
                            
                            let settings = app.state::<SettingsState>();
                            // Image files are always captured — single or
                            // multi-selection. Other file types follow the
                            // "capture files" setting.
                            let all_image_files = files.iter().all(|f| {
                                let lower = f.to_lowercase();
                                lower.ends_with(".gif")
                                    || lower.ends_with(".png")
                                    || lower.ends_with(".jpg")
                                    || lower.ends_with(".jpeg")
                                    || lower.ends_with(".jfif")
                                    || lower.ends_with(".bmp")
                                    || lower.ends_with(".webp")
                                    // NOTE: .avif intentionally excluded — the image crate
                                    // only ships an *encoder* for AVIF (no decoder), so
                                    // pasting AVIF through the image pipeline would always
                                    // fail. AVIF files stay plain files (CF_HDROP).
                                    || lower.ends_with(".svg")
                            });
                            if all_image_files || should_capture_file_entries(settings.capture_files.load(Ordering::Relaxed)) {
                                process_new_entry(&app, ClipboardData::Files(files), None, Some(source_snapshot.clone()));
                            }
                        }
                    }
                    handled = true;
                }
            }
        }

        // 2. Check Image
        if !handled {
            let settings = app.state::<SettingsState>();
            let rich_text_enabled = settings.capture_rich_text.load(Ordering::Relaxed);
            let has_text = read_clipboard_text_once(&mut clipboard, &mut cached_text)
                .map(|t| !t.trim().is_empty())
                .unwrap_or(false);
            let has_image = unsafe {
                crate::infrastructure::windows_api::win_clipboard::clipboard_has_image()
            };

            // 富文本判定不再要求剪贴板必须有纯文本（修复 HTML-only 漏捕）：
            // - 纯文本 + HTML → 富文本
            // - 仅 HTML（无纯文本、无图片）→ 富文本（文本从 HTML 提取）
            // - HTML + 图片但无纯文本（如网页复制图片）→ 仍按图片捕获
            let has_rich_html = if rich_text_enabled {
                let html_non_empty = read_clipboard_html_once(&mut cached_html)
                    .as_deref()
                    .and_then(parse_cf_html)
                    .map(|html| !html.trim().is_empty())
                    .unwrap_or(false);
                html_non_empty && (has_text || !has_image)
            } else {
                false
            };

            // Rich text wins over image when rich HTML exists; image remains fallback for pure image content.
            if !has_rich_html && (!sequential || has_image || !has_text) {
                unsafe {
                    let mut gif_data_opt = None;
                    for name in ["GIF", "Animated GIF", "gif", "image/gif", "Graphics Interchange Format"] {
                        if let Some(data) = crate::infrastructure::windows_api::win_clipboard::get_clipboard_raw_format(name) {
                            gif_data_opt = Some(data);
                            break;
                        }
                    }

                    if let Some(gif_data) = gif_data_opt {
                        if !still_current() { return; }
                        let mut hasher = std::collections::hash_map::DefaultHasher::new();
                        use std::hash::{Hash, Hasher};
                        gif_data.hash(&mut hasher);
                        let hash = hasher.finish();
                        handled = true;

                        if sequential || hash != monitor_state.last_image_hash {
                            let last_app_hash = crate::LAST_APP_SET_HASH.load(Ordering::SeqCst);
                            let last_app_time = crate::LAST_APP_SET_TIMESTAMP.load(Ordering::SeqCst);
                            let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                            let last_app_hash_alt = crate::LAST_APP_SET_HASH_ALT.load(Ordering::SeqCst);

                            if !sequential && last_app_hash != 0 && (last_app_hash == hash || last_app_hash_alt == hash) && (now_secs - last_app_time) < 10 {
                                crate::LAST_APP_SET_HASH.store(0, Ordering::SeqCst);
                                crate::LAST_APP_SET_HASH_ALT.store(0, Ordering::SeqCst);
                            } else {
                                let b64 = base64::engine::general_purpose::STANDARD.encode(gif_data);
                                process_new_entry(&app, ClipboardData::Image { data_url: format!("data:image/gif;base64,{}", b64) }, None, Some(source_snapshot.clone()));
                                monitor_state.last_text = String::new();
                            }
                            monitor_state.last_image_hash = hash;
                        }
                    }

                    if !handled {
                        // Sequential capture skipped the content hash pass,
                        // so no other consumer needs a copy of the bitmap.
                        let image = if sequential {
                            crate::infrastructure::windows_api::win_clipboard::get_clipboard_image()
                        } else {
                            read_clipboard_image_once(&mut cached_image)
                        };
                        if let Some(image) = image {
                            if !still_current() { return; }
                            let mut hasher = std::collections::hash_map::DefaultHasher::new();
                            use std::hash::{Hash, Hasher};
                            image.bytes.hash(&mut hasher);
                            let hash = hasher.finish();

                            if sequential || hash != monitor_state.last_image_hash {
                                let last_app_hash = crate::LAST_APP_SET_HASH.load(Ordering::SeqCst);
                                let last_app_time = crate::LAST_APP_SET_TIMESTAMP.load(Ordering::SeqCst);
                                let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                                let last_app_hash_alt = crate::LAST_APP_SET_HASH_ALT.load(Ordering::SeqCst);

                                if !sequential && last_app_hash != 0 && (last_app_hash == hash || last_app_hash_alt == hash) && (now_secs - last_app_time) < 10 {
                                    crate::LAST_APP_SET_HASH.store(0, Ordering::SeqCst);
                                    crate::LAST_APP_SET_HASH_ALT.store(0, Ordering::SeqCst);
                                } else {
                                    if let Some(img_buf) = image::RgbaImage::from_raw(image.width as u32, image.height as u32, image.bytes) {
                                        let mut bytes: Vec<u8> = Vec::new();
                                        let mut cursor = std::io::Cursor::new(&mut bytes);
                                        // Fast PNG encoding — default compression made
                                        // large screenshots delay capture.
                                        let encoder = image::codecs::png::PngEncoder::new_with_quality(
                                            &mut cursor,
                                            image::codecs::png::CompressionType::Fast,
                                            image::codecs::png::FilterType::NoFilter,
                                        );
                                        if encoder.write_image(
                                            img_buf.as_raw(),
                                            image.width as u32,
                                            image.height as u32,
                                            image::ExtendedColorType::Rgba8,
                                        ).is_ok() {
                                            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                                            process_new_entry(&app, ClipboardData::Image { data_url: format!("data:image/png;base64,{}", b64) }, None, Some(source_snapshot.clone()));
                                            handled = true;
                                        }
                                    }
                                }
                                monitor_state.last_image_hash = hash;
                            }
                        }
                    }
                }
            }
        }

        // 3. Check Text
        if !handled {
            let text_opt = read_clipboard_text_once(&mut clipboard, &mut cached_text);
            if !still_current() { return; }
            let has_nonempty_text = text_opt.as_ref().map(|t| !t.is_empty()).unwrap_or(false);

            if has_nonempty_text {
                if let Some(cleaned) = transformed_text {
                    monitor_state.last_text = cleaned.clone();
                    process_new_entry(&app, ClipboardData::Text(cleaned), None, Some(source_snapshot));
                    return;
                }
                let text = text_opt.unwrap();
                let settings = app.state::<SettingsState>();

                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                use std::hash::{Hash, Hasher};
                text.trim().replace("\r\n", "\n").hash(&mut hasher);
                let current_hash = hasher.finish();

                let last_app_hash = crate::LAST_APP_SET_HASH.load(Ordering::SeqCst);
                let last_app_time = crate::LAST_APP_SET_TIMESTAMP.load(Ordering::SeqCst);
                let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

                if !sequential && (last_app_hash != 0 && (current_hash == last_app_hash || current_hash == crate::LAST_APP_SET_HASH_ALT.load(Ordering::SeqCst))) && (now_secs - last_app_time) < 10 {
                    crate::LAST_APP_SET_HASH.store(0, Ordering::SeqCst);
                    crate::LAST_APP_SET_HASH_ALT.store(0, Ordering::SeqCst);
                    monitor_state.last_text = text.clone();
                    return;
                }

                if settings.capture_rich_text.load(Ordering::Relaxed) {
                    if let Some(html) = read_clipboard_html_once(&mut cached_html)
                        .as_deref()
                        .and_then(parse_cf_html)
                    {
                        if !html.trim().is_empty() {
                            let mut html_to_store = html;

                            // If source clipboard also carries an image format, keep it as a rich fallback
                            // so paste targets can choose image/HTML/text based on their own priority rules.
                            // 先做无拷贝的格式探测：纯文本富文本复制不再白跑图片兜底重试。
                            if unsafe { crate::infrastructure::windows_api::win_clipboard::clipboard_has_image() } {
                                if let Some(data_url) = clipboard_image_fallback_data_url() {
                                    html_to_store = attach_rich_image_fallback(&html_to_store, &data_url);
                                }
                            }

                            if !still_current() { return; }
                            monitor_state.last_text = text.clone();
                            process_new_entry(
                                &app,
                                ClipboardData::RichText {
                                    text: text.clone(),
                                    html: html_to_store,
                                },
                                None,
                                Some(source_snapshot.clone()),
                            );
                            handled = true;
                        }
                    }
                }

                if !handled {
                    if last_app_hash != 0 { crate::LAST_APP_SET_HASH.store(0, Ordering::SeqCst); }
                    monitor_state.last_text = text.clone();
                    process_new_entry(&app, ClipboardData::Text(text), None, Some(source_snapshot.clone()));
                }
            } else if app.state::<SettingsState>().capture_rich_text.load(Ordering::Relaxed) {
                // HTML-only 剪贴板（无 CF_UNICODETEXT、无图片）：
                // 从 HTML 提取纯文本作为内容，按富文本条目捕获（修复 HTML-only 漏捕）。
                if let Some(html) = read_clipboard_html_once(&mut cached_html)
                    .as_deref()
                    .and_then(parse_cf_html)
                {
                    if !html.trim().is_empty() {
                        if !still_current() { return; }
                        let derived = derive_rich_text_content("", Some(&html));
                        if !derived.trim().is_empty() {
                            monitor_state.last_text = String::new();
                            process_new_entry(
                                &app,
                                ClipboardData::RichText { text: derived, html },
                                None,
                                Some(source_snapshot.clone()),
                            );
                        }
                    }
                }
            }
        }
    }));
}

pub use pipeline::{ClipboardData, ClipboardPipeline, PipelineContext};
pub use utils::{build_entry_preview, derive_rich_text_content, repair_html_fragment, truncate_html_for_preview, build_image_thumbnail_data_url, build_image_preview_data_url};

pub fn process_new_entry(
    app_handle: &AppHandle,
    data: ClipboardData,
    source_override: Option<String>,
    source_snapshot: Option<crate::infrastructure::windows_api::window_tracker::ActiveAppInfo>,
) {
    let mut ctx = PipelineContext::new(app_handle.clone(), data, source_snapshot);
    if let Some(source) = source_override {
        ctx.source_app = source;
        ctx.source_app_path = None;
    }

    let pipeline = ClipboardPipeline::new();
    pipeline.execute(&mut ctx);
}


#[cfg(test)]
mod tests {
    use super::{is_snipping_tool_source, settle_delay_ms, should_capture_file_entries, should_capture_sequence};
    use super::transform_copy;
    use crate::infrastructure::windows_api::window_tracker::ActiveAppInfo;

    #[test]
    fn browser_pdf_wraps_require_a_pdf_title_and_enabled_option() {
        let paragraphs = "第一段因排版\r\n分成两行。\r\n\r\n第二段。";
        let expected = "第一段因排版分成两行。\r\n\r\n第二段。";
        for (exe, title) in [
            ("AcroRd32.EXE", ""), ("FoxitPDFReader.exe", ""), ("wpspdf.exe", ""),
            ("msedge.exe", "讲义.PDF - Microsoft Edge"), ("chrome.exe", "report.pdf"),
            ("firefox.exe", "讲义.pdf — Mozilla Firefox"),
        ] {
            assert_eq!(transform_copy(paragraphs, false, true, exe, || Some(title.into())).as_deref(),
                Some(expected), "{exe}");
        }
        for (exe, title) in [
            ("notepad.exe", "讲义.pdf - 记事本"), ("msedge.exe", "新闻首页"),
            ("firefox.exe", "some.pdf.html"), ("wps.exe", "讲义.docx"),
        ] {
            assert_eq!(transform_copy(paragraphs, true, true, exe, || Some(title.into())), None);
        }
        assert_eq!(transform_copy(paragraphs, true, false, "Acrobat.exe", || unreachable!()), None);
    }

    #[test]
    fn link_cleaning_works_independently_of_pdf_repair() {
        let link = "https://www.bilibili.com/video/BVabc/?p=4&vd_source=abc&t=33";
        assert_eq!(transform_copy(link, false, true, "Acrobat.exe", || unreachable!()), None);
        let result = transform_copy(link, true, false, "chrome.exe", || unreachable!()).unwrap();
        assert_eq!(result, "https://www.bilibili.com/video/BVabc/?p=4&t=33");
        assert_eq!(super::detect_content_type(&result), "url");
        assert_eq!(transform_copy(&result, true, true, "chrome.exe", || unreachable!()), None);
    }

    #[test]
    fn sequential_copies_are_distinguished_by_sequence_not_payload() {
        let mut previous = 10;
        let mut accepted = Vec::new();
        // The same text is copied twice, pasted by us, then copied again.
        // Simulate duplicate WM_CLIPBOARDUPDATE events at each step.
        for (current, own_write) in [
            (11, None), (11, None), (12, None), (12, None),
            (13, Some(13)), (13, Some(13)), (14, Some(13)), (14, Some(13)),
        ] {
            if should_capture_sequence(current, previous, own_write) {
                accepted.push(current);
                previous = current;
            }
        }
        assert_eq!(accepted, [11, 12, 14]);
        assert!(should_capture_sequence(0, u32::MAX, Some(u32::MAX)));
    }

    #[test]
    fn sequential_mode_reads_immediately_without_changing_normal_delays() {
        assert_eq!(settle_delay_ms(true, false), 0);
        assert_eq!(settle_delay_ms(true, true), 0);
        assert_eq!(settle_delay_ms(false, false), 100);
        assert_eq!(settle_delay_ms(false, true), 1200);
    }

    #[test]
    fn detects_snipping_tool_by_process_name() {
        let source = ActiveAppInfo {
            app_name: "SnippingTool.exe".to_string(),
            process_path: Some(r"C:\Windows\System32\SnippingTool.exe".to_string()),
        };

        assert!(is_snipping_tool_source(&source));
    }

    #[test]
    fn detects_legacy_screen_sketch_source() {
        let source = ActiveAppInfo {
            app_name: "ApplicationFrameHost.exe".to_string(),
            process_path: Some(
                r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch_2022.2405.32.0_x64__8wekyb3d8bbwe\ScreenSketch.exe"
                    .to_string(),
            ),
        };

        assert!(is_snipping_tool_source(&source));
    }

    #[test]
    fn ignores_normal_apps() {
        let source = ActiveAppInfo {
            app_name: "WINWORD.EXE".to_string(),
            process_path: Some(r"C:\Program Files\Microsoft Office\root\Office16\WINWORD.EXE".to_string()),
        };

        assert!(!is_snipping_tool_source(&source));
    }

    #[test]
    fn file_capture_follows_setting_when_disabled() {
        assert!(!should_capture_file_entries(false));
    }

    #[test]
    fn file_capture_follows_setting_when_enabled() {
        assert!(should_capture_file_entries(true));
    }
}
