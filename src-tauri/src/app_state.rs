use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use crate::domain::models::ClipboardEntry;
use crate::services::encryption_queue::EncryptionQueue;

pub struct SettingsState {
    pub deduplicate: AtomicBool,
    pub persistent: AtomicBool,
    pub theme: Mutex<String>,
    pub capture_files: AtomicBool,
    pub clean_link_tracking: AtomicBool,
    pub merge_pdf_lines: AtomicBool,
    pub capture_rich_text: AtomicBool,
    pub silent_start: AtomicBool,
    pub delete_after_paste: AtomicBool,
    pub privacy_protection: AtomicBool,
    pub privacy_protection_kinds: Mutex<Vec<String>>,
    pub privacy_protection_custom_rules: Mutex<Vec<String>>,
    pub sequential_mode: AtomicBool,
    // Keep the user's choice even when Windows requires a temporary binding.
    pub preferred_sequential_hotkey: Mutex<String>,
    pub sequential_paste_hotkey: Mutex<String>,
    pub rich_paste_hotkey: Mutex<String>,
    pub search_hotkey: Mutex<String>,
    pub sound_enabled: AtomicBool,
    pub hide_tray_icon: AtomicBool,
    pub lightweight_mode: AtomicBool,
    pub edge_docking: AtomicBool,
    pub follow_mouse: AtomicBool,
    pub follow_caret: AtomicBool,
    pub arrow_key_selection: AtomicBool,
    pub main_hotkey: Mutex<String>,
    pub quick_paste_enabled: AtomicBool,
    /// Cached `app.paste_method`. The paste pipeline must not touch the DB
    /// between the user's gesture and the synthetic Ctrl+V keystroke: a
    /// running search used to hold the connection mutex and delayed the
    /// keystroke by seconds after the panel was already hidden.
    pub paste_method: Mutex<String>,
    pub monitors: Mutex<Vec<tauri::Monitor>>,
}

#[derive(Default)]
pub struct PasteQueueState {
    pub items: VecDeque<i64>,
    // One foreground window per requested step, including the in-flight step.
    pub targets: VecDeque<usize>,
    pub last_press: Option<std::time::Instant>,
    pub generation: u64,
    pub running: bool,
}

#[derive(Default)]
pub struct PasteQueue(pub Mutex<PasteQueueState>);

// Session-only images must never send recognized text to the on-disk index.
// When taking both locks, always lock the entries before the OCR cache.
#[derive(Default)]
pub struct SessionHistory(
    pub Mutex<VecDeque<ClipboardEntry>>,
    Mutex<std::collections::HashMap<i64, String>>,
);

impl SessionHistory {
    pub fn forget_ocr(&self, id: i64) {
        if id < 0 {
            self.1.lock().unwrap().remove(&id);
        }
    }

    pub fn store_ocr(&self, id: i64, content: &str, key: String) -> bool {
        let entries = self.0.lock().unwrap();
        if id >= 0 || !content.starts_with("data:image/") || !entries.iter().any(|e| {
            e.id == id && e.content_type == "image" && e.content == content
                && !crate::services::image_ocr::is_private(&e.tags)
        }) {
            return false;
        }
        self.1.lock().unwrap().insert(id, key);
        true
    }

    pub fn matches_ocr(&self, entry: &ClipboardEntry, key: &str) -> bool {
        entry.id < 0 && entry.content_type == "image" && !key.is_empty()
            && !crate::services::image_ocr::is_private(&entry.tags)
            && self.1.lock().unwrap().get(&entry.id).is_some_and(|s| s.contains(key))
    }
}

pub struct AppDataDir(pub Mutex<std::path::PathBuf>);

pub struct EncryptionQueueState(pub EncryptionQueue);
