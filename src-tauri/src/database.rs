use rusqlite::{Connection, Result};

use base64::Engine;

pub use crate::infrastructure::encryption::{self, ENCRYPT_PREFIX};

pub use crate::domain::models::ClipboardEntry;
use crate::infrastructure::repository::clipboard_repo::SqliteClipboardRepository;
use crate::infrastructure::repository::settings_repo::SqliteSettingsRepository;
use crate::infrastructure::repository::tag_repo::SqliteTagRepository;
use crate::infrastructure::repository::sticky_repo::SqliteStickyRepository;
use std::sync::{Arc, Mutex};

pub struct DbState {
    pub conn: Arc<Mutex<Connection>>,
    pub repo: SqliteClipboardRepository,
    /// Read-only connection used exclusively by search. WAL lets it read
    /// concurrently with the write connection, so a slow LIKE scan can no
    /// longer block paste/bookkeeping work behind the shared mutex.
    pub search_repo: SqliteClipboardRepository,
    pub settings_repo: SqliteSettingsRepository,
    pub tag_repo: SqliteTagRepository,
    pub sticky_repo: SqliteStickyRepository,
}

const SENSITIVE_KEYS: &[&str] = &[
    "mqtt_password",
    "ai_profiles",
    "cloud_sync_api_key",
    "cloud_sync_webdav_password",
];

pub const SENSITIVE_TAGS: &[&str] = &[
    "sensitive",
    "密码",
];

pub fn is_sensitive_key(key: &str) -> bool {
    SENSITIVE_KEYS.iter().any(|k| k.eq_ignore_ascii_case(key))
}

pub fn has_sensitive_tag(tags: &[String]) -> bool {
    tags.iter().any(|t| {
        SENSITIVE_TAGS
            .iter()
            .any(|s| s.eq_ignore_ascii_case(t))
    })
}

pub fn is_text_type(content_type: &str) -> bool {
    matches!(content_type, "text" | "code" | "url" | "rich_text")
}

fn normalize_text(content: &str) -> String {
    content.trim().replace("\r\n", "\n")
}

pub fn calc_text_hash(content: &str) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let normalized = normalize_text(content);
    let mut hasher = DefaultHasher::new();
    normalized.hash(&mut hasher);
    hasher.finish()
}

pub fn calc_image_hash(base64_data: &str) -> Option<i64> {
    let parts: Vec<&str> = base64_data.splitn(2, ',').collect();
    let payload = if parts.len() == 2 { parts[1] } else { base64_data };
    let payload_clean = payload.replace("\r", "").replace("\n", "");
    
    use base64::Engine;
    let decoded = base64::engine::general_purpose::STANDARD.decode(payload_clean.trim()).ok()?;

    let img = image::load_from_memory(&decoded).ok()?;
    let thumb = img.resize_exact(32, 32, image::imageops::FilterType::Nearest);
    
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    thumb.as_bytes().hash(&mut hasher);
    Some(hasher.finish() as i64)
}

pub fn init_db(path: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
    
    // Performance and space pragmas
    conn.execute_batch("
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA auto_vacuum = FULL;
    ")?;
    
    // Run migrations
    crate::infrastructure::repository::migrations::run_migrations(&conn)?;

    // Initialize default settings
    seed_defaults(&conn)?;

    Ok(conn)
}

pub fn save_image_to_file(data_url: &str, data_dir: &std::path::Path) -> Option<String> {
    use std::io::Write;
    let parts: Vec<&str> = data_url.splitn(2, ',').collect();
    if parts.len() < 2 { return None; }

    let decoded = base64::engine::general_purpose::STANDARD.decode(parts[1]).ok()?;

    let attachments_dir = data_dir.join("attachments");
    if !attachments_dir.exists() {
        let _ = std::fs::create_dir_all(&attachments_dir);
    }

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    decoded.hash(&mut hasher);
    let hash = hasher.finish();

    // Use the MIME from the data URL for the extension: SVG bytes must not be
    // stored with a .png name — pasting such an entry would produce a broken
    // file (see clipboard_ops). Everything else keeps .png for compatibility.
    let mime = parts[0].to_ascii_lowercase();
    let ext = if mime.contains("svg") { "svg" } else { "png" };
    let file_name = format!("img_{:x}.{}", hash, ext);
    let file_path = attachments_dir.join(&file_name);
    
    if !file_path.exists() {
        let mut file = std::fs::File::create(&file_path).ok()?;
        file.write_all(&decoded).ok()?;
    }
    
    Some(file_path.to_string_lossy().to_string())
}

pub fn seed_defaults(conn: &Connection) -> Result<()> {
    // App settings
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.theme', 'fluent')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.color_mode', 'dark')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.show_app_border', 'true')",
        [],
    );
    conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.persistent', 'true')",
        [],
    )?;
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.capture_files', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.clean_link_tracking', 'true'), ('app.merge_pdf_lines', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.capture_rich_text', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.rich_text_snapshot_preview', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.deduplicate', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.silent_start', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.delete_after_paste', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.move_to_top_after_paste', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.privacy_protection', 'true')",
        [],
    );
    let _ = conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('app.privacy_protection_kinds', 'phone,idcard,email,secret')", []);
    let _ = conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('app.privacy_protection_custom_rules', '')", []);
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.use_win_v_shortcut', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.disable_hotkeys_fullscreen', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.sequential_mode', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.sequential_hotkey', 'Alt+V')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.rich_paste_hotkey', 'Ctrl+Shift+Z')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.search_hotkey', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.sticky_enabled', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.sound_enabled', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.sound_paste_enabled', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.hide_tray_icon', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.lightweight_mode', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.edge_docking', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.follow_mouse', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.arrow_key_selection', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.window_pinned', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.hotkey', 'Alt+C')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.autostart', 'true')",
        [],
    );
    let _ = conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('app.win_clipboard_disabled', 'false')", []);
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.custom_background', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.surface_opacity', '50')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.notice_v028_shown', 'true')",
        [],
    );

    // Cloud sync settings
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_enabled', 'false')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_auto', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_provider', 'webdav')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_server', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_api_key', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_interval_sec', '120')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_snapshot_interval_min', '720')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_cursor', '0')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_settings_applied_at', '0')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_url', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_username', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_password', '')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_base_path', 'winpaste-sync')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_local_seq', '0')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_op_cursor_map', '{}')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_last_snapshot_push_at', '0')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('cloud_sync_webdav_last_snapshot_pull_at', '0')",
        [],
    );

    // Paste method setting: "shift_insert" (default) or "ctrl_v"
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.paste_method', 'shift_insert')",
        [],
    );

    // Storage limit settings
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.persistent_limit_enabled', 'true')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES ('app.persistent_limit', '500')",
        [],
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repository::clipboard_repo::{SqliteClipboardRepository, ClipboardRepository};
    use crate::infrastructure::repository::settings_repo::{SqliteSettingsRepository, SettingsRepository};

    // 辅助函数：创建一个内存中的临时测试数据库
    fn setup_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        // 调用你的 init_db 逻辑（手动执行部分关键建表语句）
        conn.execute(
            "CREATE TABLE clipboard_history (
                id INTEGER PRIMARY KEY,
                content_type TEXT NOT NULL,
                content TEXT NOT NULL,
                html_content TEXT,
                source_app TEXT NOT NULL,
                source_app_path TEXT,
                source_file_path TEXT,
                timestamp INTEGER NOT NULL,
                preview TEXT NOT NULL,
                is_pinned INTEGER NOT NULL DEFAULT 0,
                content_hash INTEGER NOT NULL DEFAULT 0,
                tags TEXT NOT NULL DEFAULT '[]',
                use_count INTEGER NOT NULL DEFAULT 0,
                is_external INTEGER NOT NULL DEFAULT 0,
                pinned_order INTEGER NOT NULL DEFAULT 0
            )",
            [],
        ).unwrap();
        conn.execute(
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        ).unwrap();
        conn.execute(
            "CREATE TABLE entry_tags (
                entry_id INTEGER NOT NULL,
                tag TEXT NOT NULL,
                PRIMARY KEY (entry_id, tag)
            )",
            [],
        ).unwrap();
        conn.execute(
            "CREATE TABLE cloud_sync_tombstones (
                content_type TEXT NOT NULL,
                content_hash INTEGER NOT NULL,
                deleted_at INTEGER NOT NULL,
                PRIMARY KEY (content_type, content_hash)
            )",
            [],
        ).unwrap();
        conn.execute(
            "CREATE TABLE cloud_sync_local_index (
                sync_key TEXT PRIMARY KEY,
                digest TEXT NOT NULL
            )",
            [],
        ).unwrap();
        // Run the real migrations so tests exercise the production schema
        // (FTS index + triggers included), not a hand-rolled subset of it.
        crate::infrastructure::repository::migrations::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn test_save_and_get_history() {
        let conn = setup_test_db();
        
        let entry = ClipboardEntry {
            id: 0,
            content_type: "text".to_string(),
            content: "Hello Integration Test".to_string(),
            html_content: None,
            source_app: "TestApp".to_string(),
            source_app_path: Some("C:\\TestApp.exe".to_string()),
            source_file_path: None,
            timestamp: 123456789,
            preview: "Hello...".to_string(),
            is_pinned: false,
            tags: vec![],
            use_count: 0,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
        };

        let conn_arc = Arc::new(Mutex::new(conn));
        let repo = SqliteClipboardRepository::new(conn_arc);

        // 1. 测试保存
        let id = repo.save(&entry, None).expect("保存失败");
        assert!(id > 0);

        // 2. 测试获取
        let history = repo.get_history(10, 0, None).expect("获取历史失败");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].content, "Hello Integration Test");
        assert_eq!(history[0].source_app, "TestApp");
    }

    #[test]
    fn test_data_url_image_stays_in_database() {
        let conn = setup_test_db();

        let mut png_bytes = Vec::new();
        {
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]))
                .write_to(&mut cursor, image::ImageFormat::Png)
                .unwrap();
        }
        let data_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png_bytes)
        );

        let entry = ClipboardEntry {
            id: 0,
            content_type: "image".to_string(),
            content: data_url.clone(),
            html_content: None,
            source_app: "TestApp".to_string(),
            source_app_path: Some("C:\\TestApp.exe".to_string()),
            source_file_path: None,
            timestamp: 123456789,
            preview: "[Image Content]".to_string(),
            is_pinned: false,
            tags: vec![],
            use_count: 0,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
        };

        let conn_arc = Arc::new(Mutex::new(conn));
        let repo = SqliteClipboardRepository::new(conn_arc);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data_dir = std::env::temp_dir().join(format!("winpaste_db_test_{}_{}", std::process::id(), nanos));

        let id = repo.save(&entry, Some(&data_dir)).expect("保存失败");
        assert!(id > 0);

        let history = repo.get_history(10, 0, None).expect("获取历史失败");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].content, data_url);
        assert!(!history[0].is_external);
        assert!(!data_dir.join("attachments").exists());

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn test_history_list_filters_before_paging_and_keeps_images_available_by_id() {
        let conn = setup_test_db();
        conn.execute_batch(r#"
            INSERT INTO clipboard_history(id, content_type, content, source_app, timestamp, preview, is_pinned, is_external)
            VALUES (1, 'image', 'data:image/png;base64,picture', 'Capture', 1, 'png', 1, 0),
                   (2, 'image', 'DATA:IMAGE/GIF;BASE64,picture', 'Capture', 2, 'gif', 0, 0),
                   (3, 'image', 'data:image/svg+xml;base64,svg', 'Capture', 3, 'svg', 0, 0),
                   (4, 'image', 'C:\sample.png', 'Capture', 4, 'path', 0, 1),
                   (5, 'text', 'notes', 'Notes', 5, 'notes', 0, 0);
        "#).unwrap();
        let repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)));
        let first = repo.get_history_list(2, 0, Some("image")).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].id, 1);
        assert!(first[0].content.is_empty());
        assert_eq!(first[0].preview, "png");
        assert_eq!(first[1].content, r"C:\sample.png");
        assert!(first[1].is_external);
        let next = repo.get_history_list(2, 2, Some("image")).unwrap();
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].content, "data:image/svg+xml;base64,svg");
        assert_eq!(next[1].id, 2);
        assert!(next[1].content.is_empty());

        let all = repo.get_history_list(2, 0, None).unwrap();
        assert!(all[0].content.is_empty());
        assert_eq!(all[1].content, "notes");
        let full = repo.get_history(1, 0, Some("image")).unwrap();
        assert_eq!(full[0].content, "data:image/png;base64,picture");
        assert_eq!(repo.get_entry_content_full(1).unwrap().unwrap().0, full[0].content);
    }

    #[test]
    fn test_history_list_sensitive_image_preserves_original_and_metadata() {
        let conn = setup_test_db();
        conn.execute_batch(r#"
            INSERT INTO clipboard_history(id, content_type, content, source_app, timestamp, preview, tags)
            VALUES (1, 'image', 'data:image/png;base64,picture', 'Capture', 1, 'preview', '["sensitive"]');
        "#).unwrap();
        let conn = Arc::new(Mutex::new(conn));
        let repo = SqliteClipboardRepository::new(conn.clone());
        // The first read repairs legacy plaintext. The second reads the repaired row.
        for _ in 0..2 {
            let rows = repo.get_history_list(10, 0, Some("image")).unwrap();
            assert_eq!(rows.len(), 1);
            assert!(rows[0].content.is_empty());
            assert_eq!(rows[0].preview, "preview");
            assert!(has_sensitive_tag(&rows[0].tags));
            assert_eq!(repo.get_entry_content(1).unwrap().as_deref(), Some("data:image/png;base64,picture"));
        }
        #[cfg(all(windows, not(feature = "portable")))]
        {
            let stored: String = conn.lock().unwrap().query_row(
                "SELECT content FROM clipboard_history WHERE id=1", [], |row| row.get(0),
            ).unwrap();
            assert!(stored.starts_with(ENCRYPT_PREFIX));
        }
    }

    #[test]
    fn test_search_excludes_base64_images_but_matches_local_path() {
        let conn = setup_test_db();
        let conn_arc = Arc::new(Mutex::new(conn));
        let repo = SqliteClipboardRepository::new(conn_arc);

        let mut png_bytes = Vec::new();
        {
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
                .write_to(&mut cursor, image::ImageFormat::Png)
                .unwrap();
        }
        let data_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png_bytes)
        );

        // A screenshot without an OCR result must never match by base64 payload.
        let screenshot = ClipboardEntry {
            id: 0,
            content_type: "image".to_string(),
            content: data_url.clone(),
            html_content: None,
            source_app: "Snipping Tool".to_string(),
            source_app_path: None,
            source_file_path: None,
            timestamp: 123456789,
            preview: "[Image Content]".to_string(),
            is_pinned: false,
            tags: vec![],
            use_count: 0,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
        };
        repo.save(&screenshot, None).expect("保存失败");

        // Image copied from disk: embedded as data URL, but has a local address
        // source (xx1 folder) → searching the folder name finds it.
        let from_disk = ClipboardEntry {
            id: 0,
            content_type: "image".to_string(),
            content: data_url,
            html_content: None,
            source_app: "Explorer".to_string(),
            source_app_path: None,
            source_file_path: Some("C:\\Users\\me\\xx1\\photo.png".to_string()),
            timestamp: 123456790,
            preview: "[Image Content]".to_string(),
            is_pinned: false,
            tags: vec![],
            use_count: 0,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
        };
        repo.save(&from_disk, None).expect("保存失败");

        // The base64 payload / mime header must never match (this was the
        // freeze: every image matched "image"/"png" and the whole multi-MB
        // payload was lowercased per keystroke).
        assert!(repo.search("image", 20).unwrap().is_empty());
        assert!(repo.search("iVBOR", 20).unwrap().is_empty());

        // "png" no longer matches every screenshot through its base64 header,
        // but it still finds the disk-copied image through its local address
        // (source_file_path ...photo.png) — not through the base64 payload.
        let png = repo.search("png", 20).unwrap();
        assert_eq!(png.len(), 1);
        assert!(png[0].content.is_empty());
        assert_eq!(png[0].source_file_path.as_deref(), Some("C:\\Users\\me\\xx1\\photo.png"));

        // The local address source still participates in search.
        let found = repo.search("xx1", 20).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source_file_path.as_deref(), Some("C:\\Users\\me\\xx1\\photo.png"));
    }

    #[test]
    fn test_ocr_search_literals_type_filter_and_image_payloads() {
        let conn = setup_test_db();
        conn.execute_batch("
            INSERT INTO clipboard_history(id, content_type, content, source_app, timestamp, preview)
            VALUES (1, 'image', 'data:image/png;base64,picture', 'Capture', 1, 'preview'),
                   (2, 'text', '图片检索', 'Notes', 2, 'preview'),
                   (3, 'image', 'data:image/svg+xml;base64,svg', 'Other', 3, 'preview'),
                   (4, 'image', 'C:\\sample.png', 'Other', 4, 'preview');
        ").unwrap();
        let raw = "图 片 检\n索 AbCd";
        conn.execute(
            "INSERT INTO image_ocr_fts(rowid, search_text, raw_text, width, height, language)
             VALUES (1, ?1, ?2, 640, 480, 'zh')",
            rusqlite::params![crate::services::image_ocr::search_key(raw), raw],
        ).unwrap();
        let repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)));
        assert_eq!(repo.search("图片", 1).unwrap()[0].id, 2);
        for term in ["图", "图片", "图 片", "图 片检", "图片检索", "检索a", "aBC"] {
            let rows = repo.search_filtered(term, 1, Some("image"), true).unwrap();
            assert_eq!(rows.len(), 1, "{term}");
            assert_eq!(rows[0].id, 1);
            assert!(rows[0].content.is_empty());
        }
        for term in ["%", "_", "picture", "base64"] {
            assert!(repo.search(term, 20).unwrap().is_empty(), "{term}");
        }
        assert!(repo.search_filtered("图片", 20, Some("image"), false).unwrap().is_empty());
        assert_eq!(repo.search_filtered("图片", 20, Some("text"), true).unwrap()[0].id, 2);
        assert_eq!(repo.get_entry_content(1).unwrap().as_deref(), Some("data:image/png;base64,picture"));
        let other = repo.search("other", 20).unwrap();
        assert_eq!(other[0].content, "C:\\sample.png");
        assert_eq!(other[1].content, "data:image/svg+xml;base64,svg");
    }

    #[test]
    fn test_ocr_cache_invalidation_preserves_bookkeeping_updates() {
        let conn = setup_test_db();
        conn.execute_batch("
            INSERT INTO clipboard_history(id, content_type, content, source_app, timestamp, preview)
            VALUES (1, 'image', 'data:image/png;base64,old', 'Capture', 1, 'preview');
            INSERT INTO image_ocr_fts(rowid, search_text) VALUES (1, 'sample');
            UPDATE clipboard_history SET timestamp = 2, is_pinned = 1, use_count = 4;
            UPDATE clipboard_history SET content = content, tags = '[\"work\"]';
        ").unwrap();
        let count = || conn.query_row("SELECT count(*) FROM image_ocr_fts", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count(), 1);
        for change in [
            "UPDATE clipboard_history SET content = 'data:image/png;base64,new'",
            "INSERT OR REPLACE INTO clipboard_history(id, content_type, content, source_app, timestamp, preview)
             VALUES (1, 'image', 'data:image/png;base64,other', 'Capture', 3, 'preview')",
            "INSERT INTO entry_tags(entry_id, tag) VALUES (1, 'SenSitive')",
            "UPDATE entry_tags SET tag = '密码'",
            "UPDATE entry_tags SET tag = 'Password'",
            "UPDATE clipboard_history SET tags = '[\"密码\"]'",
            "DELETE FROM clipboard_history",
        ] {
            conn.execute("INSERT OR REPLACE INTO image_ocr_fts(rowid, search_text) VALUES (1, 'sample')", []).unwrap();
            conn.execute(change, []).unwrap();
            assert_eq!(count(), 0, "{change}");
        }
    }

    #[test]
    fn test_search_fts_substring_case_and_trigger_sync() {
        let conn = setup_test_db();
        let conn_arc = Arc::new(Mutex::new(conn));
        let repo = SqliteClipboardRepository::new(conn_arc);

        let entry = ClipboardEntry {
            id: 0,
            content_type: "text".to_string(),
            content: "Microsoft Teams 微信支付记录 会议纪要".to_string(),
            html_content: None,
            source_app: "WeChat".to_string(),
            source_app_path: None,
            source_file_path: None,
            timestamp: 123456791,
            preview: "preview".to_string(),
            is_pinned: false,
            tags: vec![],
            use_count: 0,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
        };
        let id = repo.save(&entry, None).expect("保存失败");

        // Mid-token latin substring — trigram FTS keeps LIKE semantics.
        assert_eq!(repo.search("crosof", 20).unwrap().len(), 1);
        // CJK substring via the FTS index (3+ chars).
        assert_eq!(repo.search("支付记", 20).unwrap().len(), 1);
        // 2-char term falls back to the legacy LIKE scan and still matches.
        assert_eq!(repo.search("支付", 20).unwrap().len(), 1);
        // source_app match stays (ASCII) case-insensitive like the old LIKE.
        assert_eq!(repo.search("wechat", 20).unwrap().len(), 1);

        // UPDATE trigger: a content change re-indexes the row.
        repo.update_entry_content(id, "彻底不同的内容 abcdef", "彻底不同的内容 abcdef").expect("更新失败");
        assert!(repo.search("crosof", 20).unwrap().is_empty());
        assert_eq!(repo.search("abcdef", 20).unwrap().len(), 1);

        // DELETE trigger: the row leaves the index.
        repo.delete(id, None).expect("删除失败");
        assert!(repo.search("abcdef", 20).unwrap().is_empty());
    }

    #[test]
    fn test_search_works_on_dedicated_read_only_connection() {
        // 正式版搜索跑在独立只读连接上（WAL 下与写连接并发）。这里用真实文件库
        // 验证：写连接仍在时，只读连接能读到已提交数据，FTS/触发器同步可见。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "winpaste_ro_search_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("clipboard.db");
        let db_path_str = db_path.to_string_lossy().to_string();

        let conn = init_db(&db_path_str).expect("初始化失败");
        let write_repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)));
        let entry = ClipboardEntry {
            id: 0,
            content_type: "text".to_string(),
            content: "read only connection sentinel 只读连接搜索".to_string(),
            html_content: None,
            source_app: "WinPaste".to_string(),
            source_app_path: None,
            source_file_path: None,
            timestamp: 123456792,
            preview: "preview".to_string(),
            is_pinned: false,
            tags: vec![],
            use_count: 0,
            is_external: false,
            pinned_order: 0,
            file_preview_exists: true,
        };
        write_repo.save(&entry, None).expect("保存失败");

        let ro_conn = Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("只读连接打开失败");
        let read_repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(ro_conn)));

        // 3+ 字符走 FTS，1-2 字符走 LIKE 回退，两者都必须能读到写连接的提交。
        assert_eq!(read_repo.search("sentinel", 20).unwrap().len(), 1);
        assert_eq!(read_repo.search("只读", 20).unwrap().len(), 1);

        drop(read_repo);
        drop(write_repo);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn restart_test_path(name: &str) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir()
            .join(format!("winpaste_{name}_{}_{nanos}.db", std::process::id()))
            .to_string_lossy().into_owned()
    }

    #[test]
    fn history_is_persistent_by_default_and_manual_clear_survives_restart() {
        let path = restart_test_path("history");
        {
            let conn = init_db(&path).unwrap();
            assert_eq!(SqliteSettingsRepository::get_raw(&conn, "app.persistent").unwrap().as_deref(), Some("true"));
            conn.execute(
                "INSERT INTO clipboard_history (content_type, content, source_app, timestamp, preview)
                 VALUES ('text', 'restart test', 'TestApp', 1234, 'restart test')",
                [],
            ).unwrap();
        }
        {
            let conn = init_db(&path).unwrap();
            let repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)));
            let history = repo.get_history(10, 0, None).unwrap();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].content, "restart test");
            repo.clear(None).unwrap();
        }
        let conn = init_db(&path).unwrap();
        let repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)));
        assert_eq!(repo.get_count().unwrap(), 0);
        drop(repo);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn history_upgrade_enables_persistence_once_and_preserves_limits() {
        let path = restart_test_path("upgrade");
        {
            let conn = init_db(&path).unwrap();
            // Recreate the settings and migration marker of a v13 installation.
            conn.execute_batch("
                DELETE FROM schema_migrations WHERE version = 14;
                UPDATE settings SET value = 'false' WHERE key IN ('app.persistent', 'app.persistent_limit_enabled');
                UPDATE settings SET value = '780' WHERE key = 'app.persistent_limit';
            ").unwrap();
        }
        {
            let conn = init_db(&path).unwrap();
            let settings = SqliteSettingsRepository::new(Arc::new(Mutex::new(conn)));
            assert_eq!(settings.get("app.persistent").unwrap().as_deref(), Some("true"));
            assert_eq!(settings.get("app.persistent_limit_enabled").unwrap().as_deref(), Some("false"));
            assert_eq!(settings.get("app.persistent_limit").unwrap().as_deref(), Some("780"));
            settings.set("app.persistent", "false").unwrap();
        }
        let conn = init_db(&path).unwrap();
        assert_eq!(SqliteSettingsRepository::get_raw(&conn, "app.persistent").unwrap().as_deref(), Some("false"));
        drop(conn);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn test_settings_persistence() {
        let conn = setup_test_db();
        let conn_arc = Arc::new(Mutex::new(conn));
        let repo = SqliteSettingsRepository::new(conn_arc);
        
        // 测试设置保存
        repo.set("test_key", "test_value").unwrap();
        
        // 测试设置读取
        let val = repo.get("test_key").unwrap();
        assert_eq!(val, Some("test_value".to_string()));
    }
}
