//! Offline OCR shared by previews, manual recognition and local screenshot search.
mod index;
pub use index::{enqueue, refresh_index, search_key, start_indexer};
use crate::app_state::SessionHistory;
use crate::database::DbState;
use crate::error::{AppError, AppResult};
use crate::infrastructure::repository::clipboard_repo::ClipboardRepository;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{imageops, DynamicImage, GrayImage, ImageDecoder, ImageReader, Luma};
use serde::Serialize;
use std::io::{Cursor, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Manager};
use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

const MAX_INPUT: usize = 32 * 1024 * 1024;
const MAX_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_DECODED: u64 = 128 * 1024 * 1024;
static OCR_SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static LATEST_REQUEST: AtomicU64 = AtomicU64::new(0);

pub fn is_private(tags: &[String]) -> bool {
    crate::database::has_sensitive_tag(tags) || tags.iter().any(|tag| tag.eq_ignore_ascii_case("password"))
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Ok,
    Unavailable,
    Failed,
}

#[derive(Debug, Serialize)]
pub struct ImageOcr {
    text: String,
    width: u32,
    height: u32,
    status: Status,
}

impl ImageOcr {
    fn failed() -> Self {
        Self { text: String::new(), width: 0, height: 0, status: Status::Failed }
    }
}

#[tauri::command]
pub async fn get_image_ocr(app: AppHandle, id: i64) -> AppResult<ImageOcr> {
    // One preview window: on rapid hover changes skip queued work for old cards.
    let request = LATEST_REQUEST.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let permit = OCR_SLOT.acquire().await.map_err(|e| AppError::Internal(e.to_string()))?;
    if request != LATEST_REQUEST.load(Ordering::Relaxed) {
        return Ok(ImageOcr::failed());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let db = app.state::<DbState>();
        let language = index::language(&db);
        if id > 0 {
            if let Some(hit) = index::cached(&db, id, &language) {
                return Ok(hit);
            }
        }
        let content = if id < 0 {
            let session = app.state::<SessionHistory>();
            let entries = session.0.lock().map_err(|e| AppError::Internal(e.to_string()))?;
            entries.iter().find(|e| e.id == id && e.content_type == "image")
                .map(|e| e.content.clone())
        } else {
            db.repo.get_entry_content_with_html(id)?
                .filter(|(_, kind, _)| kind == "image")
                .map(|(content, _, _)| content)
        };
        let Some(content) = content else { return Ok(ImageOcr::failed()) };
        let result = recognize(&content, Some(&language));
        index::publish(&app, id, &content, &language, &result);
        Ok(result)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

fn image_bytes(source: &str) -> Option<Vec<u8>> {
    if source.starts_with("data:image/") {
        let (header, payload) = source.split_once(',')?;
        if !header.ends_with(";base64") || payload.len() > MAX_INPUT.div_ceil(3) * 4 {
            return None;
        }
        return STANDARD.decode(payload).ok().filter(|b| b.len() <= MAX_INPUT);
    }

    let path = if source.starts_with("file://") {
        reqwest::Url::parse(source).ok()?.to_file_path().ok()?
    } else {
        std::path::PathBuf::from(source)
    };
    if !path.is_absolute() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_INPUT as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_INPUT as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= MAX_INPUT).then_some(bytes)
}

// WinRT initialization and all corresponding objects stay on this blocking worker.
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn engine(language: Option<&str>) -> Option<OcrEngine> {
    let preferred = match language {
        Some("tw") => "zh-TW",
        Some("en") => "en-US",
        _ => "zh-CN",
    };
    let language = Language::CreateLanguage(&HSTRING::from(preferred)).ok();
    language.and_then(|l| OcrEngine::TryCreateFromLanguage(&l).ok())
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
        .or_else(|| {
            let installed = OcrEngine::AvailableRecognizerLanguages().ok()?;
            OcrEngine::TryCreateFromLanguage(&installed.GetAt(0).ok()?).ok()
        })
}

fn prepare_pixels(image: DynamicImage, max_side: u32) -> GrayImage {
    let longest = image.width().max(image.height());
    let limit = max_side.min(3200) - 16;
    let image = if longest > limit { image.thumbnail(limit, limit) } else { image };
    let gray = if image.color().has_alpha() {
        // Transparent screenshot backgrounds must not become black on black.
        let pixels = image.into_luma_alpha8();
        GrayImage::from_fn(pixels.width(), pixels.height(), |x, y| {
            let [luma, alpha] = pixels.get_pixel(x, y).0;
            Luma([255 - (((255 - luma) as u16 * alpha as u16) / 255) as u8])
        })
    } else {
        image.into_luma8()
    };
    // Small cropped rows often contain text below the recognizer's glyph size.
    let factor = (limit / longest).min(3);
    let gray = if factor > 1 {
        imageops::resize(&gray, gray.width() * factor, gray.height() * factor, imageops::FilterType::Triangle)
    } else {
        gray
    };
    let mut padded = GrayImage::from_pixel(
        (gray.width() + 16).max(48),
        (gray.height() + 16).max(48),
        Luma([255]),
    );
    imageops::replace(&mut padded, &gray, 8, 8);
    padded
}

fn extract(engine: &OcrEngine, pixels: GrayImage) -> windows::core::Result<String> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(pixels.as_raw())?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?, BitmapPixelFormat::Gray8,
        pixels.width() as i32, pixels.height() as i32,
    )?;
    let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
    let mut text = Vec::new();
    for index in 0..lines.Size()? {
        let line = lines.GetAt(index)?.Text()?.to_string_lossy();
        if !line.trim().is_empty() {
            text.push(line);
        }
    }
    Ok(text.join("\n"))
}

fn recognize(content: &str, language: Option<&str>) -> ImageOcr {
    let mut result = ImageOcr::failed();
    let Some(bytes) = image_bytes(content) else { return result };
    let Ok(mut reader) = ImageReader::new(Cursor::new(bytes)).with_guessed_format() else { return result };
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODED);
    reader.limits(limits);
    let Ok(decoder) = reader.into_decoder() else { return result };
    let (width, height) = decoder.dimensions();
    result.width = width;
    result.height = height;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS
        || decoder.total_bytes() > MAX_DECODED
    {
        return result;
    }
    result.status = Status::Unavailable;
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        return result;
    }
    let _apartment = Apartment;
    let Some(engine) = engine(language) else { return result };
    let Ok(max_side) = OcrEngine::MaxImageDimension() else { return result };
    if max_side < 48 { return result }
    result.status = Status::Failed;
    let Ok(image) = DynamicImage::from_decoder(decoder) else { return result };
    if let Ok(text) = extract(&engine, prepare_pixels(image, max_side)) {
        result.text = text;
        result.status = Status::Ok;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_remote_sources_or_invalid_images() {
        assert!(image_bytes("https://example.com/image.png").is_none());
        assert!(image_bytes("data:image/png;base64,!!!").is_none());
        assert_eq!(recognize("data:image/png;base64,AA==", None).status, Status::Failed);
    }

    #[test]
    fn transparent_pixels_and_oversized_images() {
        let pixels = prepare_pixels(DynamicImage::new_rgba8(800, 400), 300);
        assert_eq!(pixels.dimensions(), (300, 158));
        assert_eq!(pixels.get_pixel(10, 10).0, [255]);
    }

    #[test]
    fn local_ocr_smoke() {
        let input = std::env::var("KongYeClipboard_OCR_TEST_IMAGE").ok();
        let mut encoded = Cursor::new(Vec::new());
        let blank = GrayImage::from_pixel(320, 120, Luma([255]));
        blank.write_to(&mut encoded, image::ImageFormat::Png).unwrap();
        let data = format!("data:image/png;base64,{}", STANDARD.encode(encoded.into_inner()));
        let result = recognize(&data, None);
        assert_eq!((result.width, result.height), (320, 120));
        if result.status == Status::Unavailable && input.is_none() {
            eprintln!("Windows OCR unavailable, skipping engine check");
            return;
        }
        assert_eq!(result.status, Status::Ok);
        assert!(result.text.is_empty());
        if let Some(path) = input {
            let result = recognize(&path, None);
            assert_eq!(result.status, Status::Ok);
            assert!(!result.text.trim().is_empty());
            eprintln!("Recognized {} characters", result.text.chars().count());
        }
    }
}
