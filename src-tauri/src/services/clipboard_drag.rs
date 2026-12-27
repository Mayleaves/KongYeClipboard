//! Drag a history entry out of the panel without replacing the system clipboard.
use super::clipboard::derive_rich_text_content;
use super::clipboard_ops::generate_cf_html;
use crate::domain::rich_image::split_rich_html_and_image_fallback;
use crate::app::commands::file_cmd::image_ext_from_bytes;
use crate::app::window_manager::hide_window_no_restore;
use crate::app_state::SessionHistory;
use crate::database::DbState;
use crate::error::{AppError, AppResult};
use crate::infrastructure::repository::clipboard_repo::ClipboardRepository;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};
use windows::{
    core::w,
    Win32::{
        Foundation::GlobalFree,
        System::{
            Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL},
            DataExchange::RegisterClipboardFormatW,
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND},
            Ole::{OleInitialize, OleUninitialize, ReleaseStgMedium, CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
            Shell::{SHCreateDataObject, SHDoDragDrop},
        },
    },
};

static DRAGGING: AtomicBool = AtomicBool::new(false);

pub fn is_dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

struct DragGuard;
impl Drop for DragGuard {
    fn drop(&mut self) {
        DRAGGING.store(false, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct DragData {
    formats: Vec<(u16, Vec<u8>)>,
    temporary_image: Option<PathBuf>,
}

impl Drop for DragData {
    fn drop(&mut self) {
        // Cancelled / failed drags have no consumer. Successful drops may read the
        // file asynchronously, so leave those for the startup cleanup.
        if let Some(path) = self.temporary_image.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

pub(super) fn checked_file_paths(paths: &str) -> AppResult<Vec<String>> {
    let mut checked = Vec::new();
    for line in paths.lines().filter(|s| !s.is_empty()) {
        let path = if let Some(uri) = line.strip_prefix("file://") {
            let decoded = urlencoding::decode(uri).map_err(|e| AppError::Validation(e.to_string()))?;
            if decoded.starts_with('/') && decoded.as_bytes().get(2) == Some(&b':') {
                decoded[1..].to_owned()
            } else {
                decoded.into_owned()
            }
        } else {
            line.to_owned()
        };
        let path = path.replace('/', "\\");
        if path.contains(['\r', '\n', '\0']) || !std::path::Path::new(&path).exists() {
            return Err(AppError::IO("File not found".into()));
        }
        checked.push(path);
    }
    if checked.is_empty() {
        return Err(AppError::IO("File not found".into()));
    }
    Ok(checked)
}

fn file_drop(paths: &str) -> AppResult<Vec<u8>> {
    // DROPFILES, followed by a double-NUL-terminated list of wide paths.
    let mut bytes = vec![0; 20];
    bytes[0] = 20;
    bytes[16] = 1;
    for path in checked_file_paths(paths)? {
        bytes.extend(utf16_bytes(&path));
    }
    bytes.extend([0, 0]);
    Ok(bytes)
}

fn prepare(content: String, kind: &str, html: Option<String>) -> AppResult<DragData> {
    let mut data = DragData::default();
    match kind {
        "image" if content.starts_with("data:image/") => {
            let (header, body) = content.split_once(',')
                .ok_or_else(|| AppError::Validation("Invalid image".into()))?;
            let bytes = STANDARD.decode(body).map_err(|e| AppError::Validation(e.to_string()))?;
            let ext = match header {
                "data:image/svg+xml;base64" => "svg",
                "data:image/bmp;base64" => "bmp",
                _ => image_ext_from_bytes(&bytes)
                    .ok_or_else(|| AppError::Validation("Invalid image format".into()))?,
            };
            let path = std::env::temp_dir().join(format!("{}_Clip_{}.{ext}", crate::APP_DISPLAY_NAME, uuid::Uuid::new_v4()));
            let mut file = std::fs::File::create_new(&path)?;
            data.temporary_image = Some(path.clone());
            std::io::Write::write_all(&mut file, &bytes)?;
            drop(file);
            data.formats.push((CF_HDROP.0, file_drop(&path.to_string_lossy())?));
            if ext == "png" {
                let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
                if png != 0 {
                    data.formats.push((png as u16, bytes));
                }
            }
        }
        "image" | "file" | "video" => {
            data.formats.push((CF_HDROP.0, file_drop(&content)?));
        }
        _ => {
            let text = if kind == "rich_text" {
                derive_rich_text_content(&content, html.as_deref())
            } else {
                content
            };
            if !text.is_empty() {
                let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
                data.formats.push((CF_UNICODETEXT.0, utf16_bytes(&text)));
            }
            if let Some(html) = html.filter(|_| kind == "rich_text") {
                let (fragment, _) = split_rich_html_and_image_fallback(&html);
                let format = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
                if !fragment.is_empty() && format != 0 {
                    let mut bytes = generate_cf_html(&fragment).into_bytes();
                    bytes.push(0);
                    data.formats.push((format as u16, bytes));
                }
            }
        }
    }
    if data.formats.is_empty() {
        return Err(AppError::Validation("Empty entry".into()));
    }
    Ok(data)
}

fn load_entry(app: &AppHandle, id: i64) -> AppResult<DragData> {
    let entry = if id < 0 {
        let session = app.state::<SessionHistory>();
        let items = session.0.lock().map_err(|e| AppError::Internal(e.to_string()))?;
        items.iter().find(|i| i.id == id)
            .map(|i| (i.content.clone(), i.content_type.clone(), i.html_content.clone()))
    } else {
        app.state::<DbState>().repo.get_entry_content_with_html(id)?
    };
    let (content, kind, html) = entry.ok_or_else(|| AppError::Validation("Entry not found".into()))?;
    prepare(content, &kind, html)
}

fn format_for(id: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: id,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}

// Only used on the OLE-initialized UI thread. SetData takes ownership on success.
fn data_object(data: &DragData) -> windows::core::Result<IDataObject> {
    unsafe {
        let object: IDataObject = SHCreateDataObject(None, None, None)?;
        for (id, bytes) in &data.formats {
            let memory = GlobalAlloc(GHND, bytes.len())?;
            let ptr = GlobalLock(memory);
            if ptr.is_null() {
                let error = windows::core::Error::from_win32();
                let _ = GlobalFree(Some(memory));
                return Err(error);
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            let mut medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: memory },
                ..Default::default()
            };
            if let Err(error) = object.SetData(&format_for(*id), &medium, true) {
                ReleaseStgMedium(&mut medium);
                return Err(error);
            }
        }
        Ok(object)
    }
}

fn run_drag(mut data: DragData) -> windows::core::Result<bool> {
    if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0 {
        return Ok(false);
    }
    unsafe { OleInitialize(None)? };
    let effect = data_object(&data).and_then(|object| unsafe {
        SHDoDragDrop(None, &object, None, DROPEFFECT_COPY)
    });
    unsafe { OleUninitialize() };
    let copied = effect?.0 & DROPEFFECT_COPY.0 != 0;
    if copied {
        data.temporary_image.take();
    }
    Ok(copied)
}

#[tauri::command]
pub async fn start_clipboard_drag(app: AppHandle, id: i64) -> AppResult<()> {
    if DRAGGING.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    let _guard = DragGuard;
    let handle = app.clone();
    let data = tauri::async_runtime::spawn_blocking(move || load_entry(&handle, id))
        .await.map_err(|e| AppError::Internal(e.to_string()))??;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(run_drag(data).map_err(|e| AppError::Internal(e.to_string())));
    })?;
    let copied = rx.await.map_err(|e| AppError::Internal(e.to_string()))??;
    if copied && !crate::WINDOW_PINNED.load(Ordering::Relaxed) {
        hide_window_no_restore(&app);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Memory::GlobalSize;

    // Exercise Windows' actual IDataObject, without moving the mouse or modifying the clipboard.
    fn round_trip(data: &DragData) {
        unsafe {
            OleInitialize(None).unwrap();
            let object = data_object(data).unwrap();
            for (id, expected) in &data.formats {
                let mut result = object.GetData(&format_for(*id)).unwrap();
                let memory = result.u.hGlobal;
                assert!(GlobalSize(memory) >= expected.len());
                let bytes = GlobalLock(memory).cast::<u8>();
                assert!(!bytes.is_null());
                assert_eq!(std::slice::from_raw_parts(bytes, expected.len()), expected);
                let _ = GlobalUnlock(memory);
                ReleaseStgMedium(&mut result);
            }
            drop(object);
            OleUninitialize();
        }
    }

    #[test]
    fn drag_full_unicode_text_and_html() {
        let text = "空叶🌿\n".repeat(1000);
        let data = prepare(text, "text", None).unwrap();
        assert_eq!(data.formats[0], (CF_UNICODETEXT.0, utf16_bytes(&"空叶🌿\r\n".repeat(1000))));
        round_trip(&data);

        let html = crate::domain::rich_image::attach_rich_image_fallback(
            "<b>测试</b><!--WINPASTE_RICH_IMAGE:private-->", "private-new.png",
        );
        let rich = prepare("测试".into(), "rich_text", Some(html)).unwrap();
        assert_eq!(rich.formats.len(), 2);
        let fragment = std::str::from_utf8(&rich.formats[1].1).unwrap();
        assert!(fragment.contains("<b>测试</b>"));
        assert!(!fragment.contains("private"));
        round_trip(&rich);
    }

    #[test]
    fn drag_files_together_and_reject_missing_paths() {
        let root = std::env::current_dir().unwrap();
        let paths = format!("{}\r\n{}", root.join("Cargo.toml").display(), root.join("Cargo.lock").display());
        let data = prepare(paths.clone(), "file", None).unwrap();
        let mut expected = utf16_bytes(&paths.replace("\r\n", "\0"));
        expected.extend([0, 0]);
        assert_eq!(data.formats[0].0, CF_HDROP.0);
        assert_eq!(data.formats[0].1[20..], expected);
        round_trip(&data);
        assert!(file_drop(&format!("{paths}\nmissing-{}", uuid::Uuid::new_v4())).is_err());
    }

    #[test]
    fn cancelled_image_drag_cleans_up_original_bytes() {
        let image = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let data = prepare(image.to_owned(), "image", None).unwrap();
        let path = data.temporary_image.clone().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), data.formats[1].1);
        round_trip(&data);
        drop(data);
        assert!(!path.exists());
        assert!(prepare("data:image/png;base64,???".into(), "image", None).is_err());
    }
}
