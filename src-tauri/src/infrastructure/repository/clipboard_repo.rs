use crate::domain::rich_image::rich_image_payload;
use crate::app_state::SessionHistory;
use rusqlite::Connection;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use crate::domain::models::{starts_with_ci, ClipboardEntry};
use crate::infrastructure::encryption;
use crate::database::{
    calc_text_hash, calc_image_hash, 
    ENCRYPT_PREFIX,
    is_text_type, has_sensitive_tag
};
use rusqlite::params;
use crate::infrastructure::repository::settings_repo::SqliteSettingsRepository;
use urlencoding::decode;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn is_syncable_content_type(content_type: &str) -> bool {
    matches!(content_type, "text" | "code" | "url" | "rich_text" | "image")
}

/// Search generation counter. Every new keystroke search bumps this once;
/// an in-flight search compares its captured generation at batch boundaries
/// and bails out early when a newer search superseded it. Without this,
/// every debounced keystroke queued a full table scan + decrypt scan on the
/// single connection mutex, and paste operations (which need the same
/// mutex) had to wait for the whole backlog.
static SEARCH_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn bump_search_generation() {
    SEARCH_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

fn current_search_generation() -> u64 {
    SEARCH_GENERATION.load(std::sync::atomic::Ordering::SeqCst)
}

fn is_search_stale(gen: u64) -> bool {
    current_search_generation() != gen
}

/// Build an FTS5 MATCH expression with LIKE-equivalent substring semantics:
/// the whole term becomes one double-quoted phrase, which the trigram
/// tokenizer treats as a literal substring pattern (works for CJK too,
/// unlike token-prefix matching). Returns None for terms the trigram
/// tokenizer cannot match (< 3 characters) — callers fall back to the
/// literal substring checks for those.
fn build_fts_match(term: &str) -> Option<String> {
    let trimmed = term.trim();
    if trimmed.chars().count() < 3 {
        return None;
    }
    Some(format!("\"{}\"", trimmed.replace('"', "\"\"")))
}

/// Raw search row as read from SQLite (content/preview/html still possibly
/// encrypted). Decryption happens after the connection lock is released.
type SearchRawRow = (
    i64,            // id
    String,         // content_type
    String,         // content
    Option<String>, // html_content
    String,         // source_app
    i64,            // timestamp
    String,         // preview
    i32,            // is_pinned
    String,         // tags JSON
    i32,            // use_count
    i32,            // is_external
    i64,            // pinned_order
    Option<String>, // source_app_path
    Option<String>, // source_file_path
);

/// Search and history lists fetch raster thumbnails by id. Never collect hundreds
/// of multi-MB data URLs just to return the matches. Keep the column order
/// in sync with `map_search_row`.
const SEARCH_SELECT_COLS: &str = "ch.id, ch.content_type,
    CASE WHEN ch.content_type = 'image' AND ch.is_external = 0
          AND substr(ch.content, 1, 11) LIKE 'data:image/'
          AND substr(ch.content, 1, 14) NOT LIKE 'data:image/svg'
         THEN '' ELSE ch.content END,
    ch.html_content, ch.source_app, ch.timestamp, ch.preview, ch.is_pinned, ch.tags,
    ch.use_count, ch.is_external, ch.pinned_order, ch.source_app_path, ch.source_file_path";

/// Run a search query and collect raw rows. The caller holds the connection
/// lock; keep this strictly to SQL I/O (no decryption) so the lock is held
/// for the shortest possible time.
fn run_search_query(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Vec<SearchRawRow>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params, map_search_row).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

fn map_search_row(row: &rusqlite::Row) -> rusqlite::Result<SearchRawRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3).ok(),
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get::<_, String>(8).unwrap_or_else(|_| "[]".to_string()),
        row.get(9).unwrap_or(0),
        row.get(10)?,
        row.get(11).unwrap_or(0),
        row.get(12).unwrap_or(None),
        row.get(13).unwrap_or(None),
    ))
}


pub trait ClipboardRepository {
    fn save(&self, entry: &ClipboardEntry, data_dir: Option<&std::path::Path>) -> Result<i64, String>;
    fn get_history(&self, limit: i32, offset: i32, content_type: Option<&str>) -> Result<Vec<ClipboardEntry>, String>;
    fn search(&self, query: &str, limit: i32) -> Result<Vec<ClipboardEntry>, String>;
    fn delete(&self, id: i64, data_dir: Option<&std::path::Path>) -> Result<(), String>;
    fn clear(&self, data_dir: Option<&std::path::Path>) -> Result<(), String>;
    fn get_count(&self) -> Result<i64, String>;
    fn increment_use_count(&self, id: i64) -> Result<(), String>;
    fn touch_entry(&self, id: i64, timestamp: i64) -> Result<(), String>;
    fn update_pinned_order(&self, session: &SessionHistory, orders: Vec<(i64, i64)>) -> Result<(), String>;
    fn get_entry_by_id(&self, id: i64) -> Result<Option<ClipboardEntry>, String>;
    fn get_entry_by_content(&self, content: &str, content_type: Option<&str>) -> Result<Option<i64>, String>;
    fn update_entry_content(&self, id: i64, content: &str, preview: &str) -> Result<(), String>;
    fn get_entry_content(&self, id: i64) -> Result<Option<String>, String>;
    fn get_entry_content_full(&self, id: i64) -> Result<Option<(String, String)>, String>;
    fn get_entry_content_with_html(&self, id: i64) -> Result<Option<(String, String, Option<String>)>, String>;
}

pub struct SqliteClipboardRepository {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, serde::Serialize)]
pub struct ClipboardPosition {
    pub id: i64,
    pub is_pinned: bool,
    pub timestamp: i64,
    pub pinned_order: i64,
}

// The SQL limit must be applied to the same order as the merged session list.
const HISTORY_ORDER: &str = "ch.is_pinned DESC, ch.pinned_order DESC, ch.timestamp DESC, ch.id DESC";

pub(crate) fn history_order(entry: &ClipboardEntry) -> std::cmp::Reverse<(bool, i64, i64, i64)> {
    std::cmp::Reverse((entry.is_pinned, entry.pinned_order, entry.timestamp, entry.id))
}


impl SqliteClipboardRepository {
    pub fn new(conn: Arc<Mutex<Connection>>) -> Self {
        Self { conn }
    }

    pub fn encrypt_entry_with_conn(&self, conn: &Connection, id: i64) -> Result<(), String> {
        let (content_raw, preview_raw, html_raw, content_type, content_hash): (String, String, Option<String>, String, i64) =
            conn.query_row(
                "SELECT content, preview, html_content, content_type, content_hash FROM clipboard_history WHERE id = ?",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2).ok(), row.get(3)?, row.get(4)?)),
            ).map_err(|e| e.to_string())?;

        let already_encrypted = content_raw.starts_with(ENCRYPT_PREFIX)
            && preview_raw.starts_with(ENCRYPT_PREFIX)
            && html_raw
                .as_ref()
                .map(|h| h.starts_with(ENCRYPT_PREFIX))
                .unwrap_or(true);
        if already_encrypted {
            return Ok(());
        }

        let content_plain = self.maybe_decrypt_text(&content_raw);
        let preview_plain = self.maybe_decrypt_text(&preview_raw);
        let html_plain = html_raw.map(|h| self.maybe_decrypt_text(&h));

        let content_enc = self.maybe_encrypt_text(&content_plain);
        let preview_enc = self.maybe_encrypt_text(&preview_plain);
        let html_enc = html_plain.as_ref().map(|h| self.maybe_encrypt_text(h));
        let new_hash = if is_text_type(&content_type) {
            calc_text_hash(&content_plain) as i64
        } else {
            content_hash
        };

        conn.execute(
            "UPDATE clipboard_history SET content = ?, preview = ?, html_content = ?, content_hash = ? WHERE id = ?",
            params![content_enc, preview_enc, html_enc, new_hash, id],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn decrypt_entry_with_conn(&self, conn: &Connection, id: i64) -> Result<(), String> {
        let (content_raw, preview_raw, html_raw, content_type, content_hash): (String, String, Option<String>, String, i64) =
            conn.query_row(
                "SELECT content, preview, html_content, content_type, content_hash FROM clipboard_history WHERE id = ?",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2).ok(), row.get(3)?, row.get(4)?)),
            ).map_err(|e| e.to_string())?;

        let any_encrypted = content_raw.starts_with(ENCRYPT_PREFIX)
            || preview_raw.starts_with(ENCRYPT_PREFIX)
            || html_raw
                .as_ref()
                .map(|h| h.starts_with(ENCRYPT_PREFIX))
                .unwrap_or(false);
        if !any_encrypted {
            return Ok(());
        }

        let content_plain = self.maybe_decrypt_text(&content_raw);
        let preview_plain = self.maybe_decrypt_text(&preview_raw);
        let html_plain = html_raw.map(|h| self.maybe_decrypt_text(&h));
        let new_hash = if is_text_type(&content_type) {
            calc_text_hash(&content_plain) as i64
        } else {
            content_hash
        };

        conn.execute(
            "UPDATE clipboard_history SET content = ?, preview = ?, html_content = ?, content_hash = ? WHERE id = ?",
            params![content_plain, preview_plain, html_plain, new_hash, id],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn sync_entry_tags_with_conn(
        &self,
        conn: &Connection,
        entry_id: i64,
        tags: &[String],
    ) -> Result<(), String> {
        conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![entry_id])
            .map_err(|e| e.to_string())?;
        for tag in tags {
            let clean = tag.trim();
            if clean.is_empty() {
                continue;
            }
            conn.execute(
                "INSERT OR IGNORE INTO entry_tags (entry_id, tag) VALUES (?1, ?2)",
                params![entry_id, clean],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn upsert_tombstone_with_conn(
        &self,
        conn: &Connection,
        content_type: &str,
        content_hash: i64,
        deleted_at: i64,
    ) -> Result<(), String> {
        if !is_syncable_content_type(content_type) || content_hash == 0 {
            return Ok(());
        }

        conn.execute(
            "INSERT INTO cloud_sync_tombstones (content_type, content_hash, deleted_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(content_type, content_hash)
             DO UPDATE SET deleted_at = MAX(cloud_sync_tombstones.deleted_at, excluded.deleted_at)",
            params![content_type, content_hash, deleted_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn clear_tombstone_with_conn(
        &self,
        conn: &Connection,
        content_type: &str,
        content_hash: i64,
    ) -> Result<(), String> {
        if !is_syncable_content_type(content_type) || content_hash == 0 {
            return Ok(());
        }

        conn.execute(
            "DELETE FROM cloud_sync_tombstones WHERE content_type = ?1 AND content_hash = ?2",
            params![content_type, content_hash],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn maybe_encrypt_text(&self, value: &str) -> String {
        #[cfg(not(feature = "portable"))]
        {
            if value.starts_with(ENCRYPT_PREFIX) {
                return value.to_string();
            }
            encryption::encrypt_value(value).unwrap_or_else(|| value.to_string())
        }
        #[cfg(feature = "portable")]
        {
            value.to_string()
        }
    }

    fn maybe_decrypt_text(&self, value: &str) -> String {
        if value.starts_with(ENCRYPT_PREFIX) {
            encryption::decrypt_value(value).unwrap_or_else(|| value.to_string())
        } else {
            value.to_string()
        }
    }

    /// Search decrypts after releasing the reader lock. History decodes one
    /// row at a time so encrypted screenshots never accumulate in memory.
    fn search_raw_row_to_entry(&self, row: SearchRawRow) -> ClipboardEntry {
        let (
            id, content_type, content_raw, html_raw, source_app, timestamp,
            preview_raw, is_pinned, tags_str, use_count, is_external,
            pinned_order, source_app_path, source_file_path,
        ) = row;
        ClipboardEntry {
            id,
            content_type,
            content: self.maybe_decrypt_text(&content_raw),
            html_content: html_raw.map(|v| self.maybe_decrypt_text(&v)),
            source_app,
            timestamp,
            preview: self.maybe_decrypt_text(&preview_raw),
            is_pinned: is_pinned == 1,
            tags: serde_json::from_str(&tags_str).unwrap_or_default(),
            use_count,
            is_external: is_external == 1,
            pinned_order,
            source_app_path,
            source_file_path,
            // No filesystem stat here — see the portable mapper below; the
            // frontend verifies external files lazily.
            file_preview_exists: true,
        }
    }

    fn fallback_payload_to_path(payload: &str) -> Option<PathBuf> {
        let value = payload.trim();
        if value.is_empty() || value.starts_with("data:image/") {
            return None;
        }

        let path_raw = if value.starts_with("file://") {
            value.trim_start_matches("file://")
        } else {
            value
        };

        let path_without_drive_prefix =
            if path_raw.starts_with('/') && path_raw.chars().nth(2) == Some(':') {
                &path_raw[1..]
            } else {
                path_raw
            };

        let decoded_path = decode(path_without_drive_prefix)
            .map(|p| p.into_owned())
            .unwrap_or_else(|_| path_without_drive_prefix.to_string());

        if decoded_path.is_empty() {
            None
        } else {
            Some(PathBuf::from(decoded_path))
        }
    }

    fn collect_attachment_paths_for_cleanup(
        &self,
        content_raw: &str,
        html_raw: Option<&str>,
        is_external: bool,
        attachments_dir: &std::path::Path,
    ) -> Vec<PathBuf> {
        let mut paths = HashSet::new();

        if is_external {
            let content_path = PathBuf::from(self.maybe_decrypt_text(content_raw));
            if content_path.starts_with(attachments_dir) {
                paths.insert(content_path);
            }
        }

        if let Some(html_raw_value) = html_raw {
            let html = self.maybe_decrypt_text(html_raw_value);
            if let Some(payload) = rich_image_payload(&html) {
                if let Some(path) = Self::fallback_payload_to_path(payload) {
                    if path.starts_with(attachments_dir) {
                        paths.insert(path);
                    }
                }
            }
        }

        paths.into_iter().collect()
    }

    pub fn save_with_conn(&self, conn: &Connection, entry: &ClipboardEntry, _data_dir: Option<&std::path::Path>) -> Result<i64, String> {
        // Encrypt only when explicitly marked as sensitive
        let should_encrypt = has_sensitive_tag(&entry.tags);

        let final_content = entry.content.clone();
        let final_is_external = entry.is_external;

        // Clipboard bitmap / embedded images (screenshots, GIFs, small local
        // image files) are stored in the database as data URLs. Only images
        // that already arrived as file paths keep their external-file mode.

        let calculated_hash = if entry.content_type == "image" {
            if entry.content.starts_with("data:") {
                calc_image_hash(&entry.content).unwrap_or(0)
            } else {
                if let Ok(img) = image::open(&entry.content) {
                     let thumb = img.resize_exact(32, 32, image::imageops::FilterType::Nearest);
                     use std::collections::hash_map::DefaultHasher;
                     use std::hash::{Hash, Hasher};
                     let mut hasher = DefaultHasher::new();
                     thumb.as_bytes().hash(&mut hasher);
                     hasher.finish() as i64
                } else {
                    0
                }
            }
        } else {
                calc_text_hash(&final_content) as i64
        };

        // Re-adding an item should clear an older delete tombstone for the same fingerprint.
        let _ = self.clear_tombstone_with_conn(conn, &entry.content_type, calculated_hash);

        let (content, preview, content_hash, html_content) = if should_encrypt {
            let encrypted_content = self.maybe_encrypt_text(&final_content);
            let encrypted_preview = self.maybe_encrypt_text(&entry.preview);
            let encrypted_html = entry
                .html_content
                .as_ref()
                .map(|html| self.maybe_encrypt_text(html));
            (encrypted_content, encrypted_preview, calculated_hash, encrypted_html)
        } else {
            (final_content, entry.preview.clone(), calculated_hash, entry.html_content.clone())
        };

        let mut seen: HashSet<String> = HashSet::new();
        let mut cleaned_tags: Vec<String> = Vec::new();
        for tag in &entry.tags {
            let t = tag.trim();
            if t.is_empty() {
                continue;
            }
            let t_owned = t.to_string();
            if seen.insert(t_owned.clone()) {
                cleaned_tags.push(t_owned);
            }
        }

        if entry.id > 0 {
            // Update existing entry (Move to top logic)
            conn.execute(
                "UPDATE clipboard_history SET 
                    content_type = ?1, 
                    content = ?2, 
                    html_content = ?3, 
                    source_app = ?4, 
                    timestamp = ?5, 
                    preview = ?6, 
                    content_hash = ?7, 
                    tags = ?8, 
                    is_external = ?9,
                    source_app_path = ?10,
                    source_file_path = ?11,
                    use_count = use_count + 1
                 WHERE id = ?12",
                params![
                    entry.content_type,
                    content,
                    html_content,
                    entry.source_app,
                    entry.timestamp,
                    preview,
                    content_hash,
                    serde_json::to_string(&cleaned_tags).unwrap_or_else(|_| "[]".to_string()),
                    if final_is_external { 1 } else { 0 },
                    entry.source_app_path.as_deref(),
                    entry.source_file_path.as_deref(),
                    entry.id
                ],
            ).map_err(|e| e.to_string())?;
            self.sync_entry_tags_with_conn(conn, entry.id, &cleaned_tags)?;
            Ok(entry.id)
        } else {
            // Insert new entry
            conn.execute(
                "INSERT INTO clipboard_history (content_type, content, html_content, source_app, timestamp, preview, is_pinned, content_hash, tags, is_external, pinned_order, source_app_path, source_file_path, use_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    entry.content_type,
                    content,
                    html_content,
                    entry.source_app,
                    entry.timestamp,
                    preview,
                    if entry.is_pinned { 1 } else { 0 },
                    content_hash,
                    serde_json::to_string(&cleaned_tags).unwrap_or_else(|_| "[]".to_string()),
                    if final_is_external { 1 } else { 0 },
                    entry.pinned_order,
                    entry.source_app_path.as_deref(),
                    entry.source_file_path.as_deref(),
                    entry.use_count
                ],
            ).map_err(|e| e.to_string())?;

            let new_id = conn.last_insert_rowid();
            self.sync_entry_tags_with_conn(conn, new_id, &cleaned_tags)?;
            Ok(new_id)
        }
    }

    pub fn delete_with_conn(&self, conn: &Connection, id: i64, data_dir: Option<&std::path::Path>) -> Result<(), String> {
        let mut tombstone: Option<(String, i64)> = None;
        // Check for external files to delete
        if let Some(dir) = data_dir {
             let attachments_dir = dir.join("attachments");
             let mut stmt = conn
                 .prepare("SELECT content, html_content, is_external, content_type, content_hash FROM clipboard_history WHERE id = ?")
                 .map_err(|e| e.to_string())?;
             
             if let Ok(entry) = stmt.query_row([id], |row| {
                 let content_raw: String = row.get(0)?;
                 let html_raw: Option<String> = row.get(1).ok();
                 let is_ext: i32 = row.get(2)?;
                 let content_type: String = row.get(3)?;
                 let content_hash: i64 = row.get(4)?;
                 Ok((content_raw, html_raw, is_ext == 1, content_type, content_hash))
             }) {
                 let files_to_remove = self.collect_attachment_paths_for_cleanup(
                     &entry.0,
                     entry.1.as_deref(),
                     entry.2,
                     &attachments_dir,
                 );
                 for path in files_to_remove {
                     if path.exists() {
                         let _ = std::fs::remove_file(path);
                     }
                 }
                 tombstone = Some((entry.3, entry.4));
             }
        } else {
            let mut stmt = conn
                .prepare("SELECT content_type, content_hash FROM clipboard_history WHERE id = ?")
                .map_err(|e| e.to_string())?;
            if let Ok(entry) = stmt.query_row([id], |row| {
                let content_type: String = row.get(0)?;
                let content_hash: i64 = row.get(1)?;
                Ok((content_type, content_hash))
            }) {
                tombstone = Some(entry);
            }
        }

        if let Some((content_type, content_hash)) = tombstone {
            let _ = self.upsert_tombstone_with_conn(conn, &content_type, content_hash, now_ms());
        }

        conn.execute("DELETE FROM clipboard_history WHERE id = ?", [id]).map_err(|e| e.to_string())?;
        let _ = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
        Ok(())
    }

    pub fn delete_metadata_with_conn(&self, conn: &Connection, id: i64) -> Result<(), String> {
        conn.execute("DELETE FROM clipboard_history WHERE id = ?", params![id]).map_err(|e| e.to_string())?;
        let _ = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
        Ok(())
    }

    pub fn find_by_content_with_conn(&self, conn: &Connection, content: &str, content_type: Option<&str>) -> Result<Option<i64>, String> {
        if content_type == Some("image") {
            if let Some(hash) = calc_image_hash(content) {
                let mut stmt = conn.prepare(
                    "SELECT id FROM clipboard_history \
                     WHERE (content_type = 'image' AND content_hash = ?) OR content = ?",
                ).map_err(|e| e.to_string())?;
                let mut rows = stmt.query(params![hash, content]).map_err(|e| e.to_string())?;
                if let Some(row) = rows.next().map_err(|e| e.to_string())? {
                    return Ok(Some(row.get(0).map_err(|e| e.to_string())?));
                }
                return Ok(None);
            }
        }

        let hash = calc_text_hash(content) as i64;
        
        if let Some(ct) = content_type {
            let mut stmt = conn.prepare(
                "SELECT id FROM clipboard_history \
                 WHERE (content_type = ? AND content_hash = ?) OR (content_type = ? AND content = ?)",
            ).map_err(|e| e.to_string())?;
            let mut rows = stmt.query(params![ct, hash, ct, content]).map_err(|e| e.to_string())?;
            if let Some(row) = rows.next().map_err(|e| e.to_string())? {
                Ok(Some(row.get(0).map_err(|e| e.to_string())?))
            } else {
                Ok(None)
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id FROM clipboard_history \
                 WHERE ((content_type IN ('text', 'rich_text', 'code', 'url')) AND content_hash = ?) OR content = ?",
            ).map_err(|e| e.to_string())?;
            let mut rows = stmt.query(params![hash, content]).map_err(|e| e.to_string())?;
            if let Some(row) = rows.next().map_err(|e| e.to_string())? {
                Ok(Some(row.get(0).map_err(|e| e.to_string())?))
            } else {
                Ok(None)
            }
        }
    }

    pub fn enforce_limit_with_conn(&self, conn: &Connection, data_dir: Option<&std::path::Path>) -> Result<Vec<i64>, String> {
        // Check if storage limit is enabled
        if let Ok(Some(limit_enabled_str)) = SqliteSettingsRepository::get_raw(conn, "app.persistent_limit_enabled") {
            if limit_enabled_str == "false" {
                return Ok(Vec::new());
            }
        }
        
        // Get the storage limit
        if let Ok(Some(limit_str)) = SqliteSettingsRepository::get_raw(conn, "app.persistent_limit") {
            if let Ok(limit) = limit_str.parse::<i32>() {
                // Count non-pinned entries that have no tags
                let count: i32 = conn.query_row(
                    "SELECT COUNT(*) FROM clipboard_history WHERE is_pinned = 0 AND (tags = '[]' OR tags IS NULL)",
                    [],
                    |row| row.get(0)
                ).map_err(|e| e.to_string())?;
                
                if count > limit {
                    // First, get the IDs that will be deleted
                    let to_delete = count - limit;
                    let deleted_ids: Vec<i64> = {
                        let mut stmt = conn.prepare(
                            "SELECT id FROM clipboard_history 
                             WHERE is_pinned = 0 AND (tags = '[]' OR tags IS NULL)
                             ORDER BY timestamp ASC 
                             LIMIT ?"
                        ).map_err(|e| e.to_string())?;
                        
                        let rows = stmt.query_map([to_delete], |row| row.get(0)).map_err(|e| e.to_string())?;
                        rows.filter_map(|r| r.ok()).collect()
                    };
                    // Actually delete records (and files if needed)
                    for id in &deleted_ids {
                        let _ = self.delete_with_conn(conn, *id, data_dir);
                    }
                    return Ok(deleted_ids);
                }
            }
        }
        
        Ok(Vec::new())
    }

    /// A card action only changes its position. The DB lock precedes the
    /// session lock, as in clipboard capture and paste-queue validation.
    pub fn promote_entry(
        &self, session: &SessionHistory, id: i64, pin: Option<bool>, move_to_top: bool,
    ) -> crate::error::AppResult<(ClipboardPosition, bool)> {
        use crate::error::AppError;
        use rusqlite::OptionalExtension;
        let missing = || AppError::Validation("Entry not found".into());
        if id == 0 { return Err(missing()); }
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction()?;
        let mut items = session.0.lock().map_err(|e| e.to_string())?;
        let item = items.iter().find(|item| item.id == id);
        let (pinned, timestamp) = if id < 0 {
            let entry = item.ok_or_else(missing)?;
            (entry.is_pinned, entry.timestamp)
        } else {
            tx.query_row(
                "SELECT is_pinned, timestamp FROM clipboard_history WHERE id = ?",
                [id], |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional()?.ok_or_else(missing)?
        };
        let is_pinned = pin.unwrap_or(pinned);
        let mut position = ClipboardPosition { id, is_pinned, timestamp, pinned_order: 0 };
        // Pinning keeps its normal group order. With promotion disabled,
        // unpinning restores the entry at its original time in normal history.
        if is_pinned || move_to_top {
            let max_sql = if is_pinned {
                "SELECT COALESCE(MAX(pinned_order), 0) FROM clipboard_history WHERE is_pinned = 1"
            } else {
                "SELECT COALESCE(MAX(timestamp), 0) FROM clipboard_history WHERE is_pinned = 0"
            };
            let db_max: i64 = tx.query_row(max_sql, [], |row| row.get(0))?;
            // Keep same-millisecond actions ordered across temporary and saved rows.
            let max = items.iter().filter(|e| e.id < 0 && e.is_pinned == is_pinned)
                .map(|e| if is_pinned { e.pinned_order } else { e.timestamp })
                .fold(db_max, i64::max);
            let next = max.checked_add(1).ok_or_else(|| AppError::Validation("History order overflow".into()))?;
            if is_pinned {
                position.pinned_order = next;
            } else {
                position.timestamp = next.max(now_ms());
            }
        }
        // Only pinning explicitly makes a temporary entry persistent. Insert
        // and assign its rank atomically. Pinned rows do not consume the limit.
        let mut index_image = false;
        if id < 0 && pin == Some(true) {
            let entry = item.ok_or_else(missing)?;
            position.id = self.save_with_conn(&tx, entry, None)?;
            index_image = entry.content_type == "image";
        }
        if position.id > 0 {
            tx.execute(
                "UPDATE clipboard_history SET is_pinned = ?, pinned_order = ?, timestamp = ? WHERE id = ?",
                params![position.is_pinned, position.pinned_order, position.timestamp, position.id],
            )?;
        }
        tx.commit()?;
        if let Some(entry) = items.iter_mut().find(|e| e.id == id) {
            entry.id = position.id;
            entry.is_pinned = position.is_pinned;
            entry.timestamp = position.timestamp;
            entry.pinned_order = position.pinned_order;
            if position.id != id { session.forget_ocr(id); }
        }
        Ok((position, index_image))
    }

    fn update_pinned_order_with_conn(&self, conn: &Connection, orders: &[(i64, i64)]) -> Result<(), String> {
        for (id, order) in orders {
            conn.execute(
                "UPDATE clipboard_history SET pinned_order = ? WHERE id = ? AND is_pinned = 1",
                params![order, id],
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn get_entry_by_id_with_conn(&self, conn: &Connection, id: i64) -> Result<Option<ClipboardEntry>, String> {
        let mut stmt = conn.prepare(
            "SELECT id, content_type, content, html_content, source_app, timestamp, preview, is_pinned, tags, use_count, is_external, pinned_order, source_app_path, source_file_path 
             FROM clipboard_history 
             WHERE id = ? 
             LIMIT 1",
        ).map_err(|e| e.to_string())?;
        let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
        if let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let tags_str: String = row.get(8).unwrap_or_else(|_| "[]".to_string());
            let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
    
            let content_raw: String = row.get(2).map_err(|e| e.to_string())?;
            let html_raw: Option<String> = row.get(3).map_err(|e| e.to_string()).unwrap_or(None);
            let preview_raw: String = row.get(6).map_err(|e| e.to_string())?;
            let content = self.maybe_decrypt_text(&content_raw);
            let preview = self.maybe_decrypt_text(&preview_raw);
            let html_content = html_raw.map(|v| self.maybe_decrypt_text(&v));
    
            Ok(Some(ClipboardEntry {
                id: row.get(0).map_err(|e| e.to_string())?,
                content_type: row.get(1).map_err(|e| e.to_string())?,
                html_content,
                source_app: row.get(4).map_err(|e| e.to_string())?,
                timestamp: row.get(5).map_err(|e| e.to_string())?,
                preview,
                is_pinned: row.get::<_, i32>(7).map_err(|e| e.to_string())? == 1,
                tags,
                use_count: row.get(9).unwrap_or(0),
                is_external: row.get::<_, i32>(10).unwrap_or(0) == 1,
                pinned_order: row.get(11).unwrap_or(0),
                source_app_path: row.get(12).unwrap_or(None),
                source_file_path: row.get(13).unwrap_or(None),
                file_preview_exists: {
                    let is_ext = row.get::<_, i32>(10).unwrap_or(0) == 1;
                    if is_ext {
                        let first_file = content.lines().next().unwrap_or(&content);
                        let clean_path = if first_file.starts_with("file://") {
                            first_file.strip_prefix("file://").unwrap_or(first_file)
                        } else {
                            first_file
                        };
                        std::path::Path::new(clean_path).exists()
                    } else {
                        true
                    }
                },
                content,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn update_entry_content_with_conn(
        &self,
        conn: &Connection,
        id: i64,
        content: &str,
        preview: &str,
    ) -> Result<(), String> {
        let (old_content_raw, content_type, tags_json) = conn
            .query_row(
                "SELECT content, content_type, tags FROM clipboard_history WHERE id = ?",
                params![id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
            )
            .map_err(|e| e.to_string())?;

        let old_content = self.maybe_decrypt_text(&old_content_raw);
        if old_content == content {
            return Ok(());
        }

        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        let should_encrypt = has_sensitive_tag(&tags);

        if is_text_type(&content_type) {
            let hash = calc_text_hash(content) as i64;
            let new_type = if content_type == "rich_text" { "text" } else { &content_type };
            if should_encrypt {
                let encrypted_content = self.maybe_encrypt_text(content);
                let encrypted_preview = self.maybe_encrypt_text(preview);
                conn.execute(
                    "UPDATE clipboard_history SET content = ?, preview = ?, content_hash = ?, html_content = NULL, content_type = ? WHERE id = ?",
                    params![encrypted_content, encrypted_preview, hash, new_type, id],
                ).map_err(|e| e.to_string())?;
            } else {
                conn.execute(
                    "UPDATE clipboard_history SET content = ?, preview = ?, content_hash = ?, html_content = NULL, content_type = ? WHERE id = ?",
                    params![content, preview, hash, new_type, id],
                ).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        if should_encrypt {
            let encrypted_content = self.maybe_encrypt_text(content);
            let encrypted_preview = self.maybe_encrypt_text(preview);
            conn.execute(
                "UPDATE clipboard_history SET content = ?, preview = ?, html_content = NULL WHERE id = ?",
                params![encrypted_content, encrypted_preview, id],
            ).map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE clipboard_history SET content = ?, preview = ?, html_content = NULL WHERE id = ?",
                params![content, preview, id],
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn get_entry_content_full_with_conn(&self, conn: &Connection, id: i64) -> Result<Option<(String, String)>, String> {
        let mut stmt =
            conn.prepare("SELECT content, content_type FROM clipboard_history WHERE id = ?").map_err(|e| e.to_string())?;
        let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
        if let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let content: String = row.get(0).map_err(|e| e.to_string())?;
            let content_type: String = row.get(1).map_err(|e| e.to_string())?;
            Ok(Some((self.maybe_decrypt_text(&content), content_type)))
        } else {
            Ok(None)
        }
    }

    pub fn get_entry_content_with_html_with_conn(
        &self,
        conn: &Connection,
        id: i64,
    ) -> Result<Option<(String, String, Option<String>)>, String> {
        let mut stmt = conn.prepare(
            "SELECT content, content_type, html_content FROM clipboard_history WHERE id = ?",
        ).map_err(|e| e.to_string())?;
        let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
        if let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let content: String = row.get(0).map_err(|e| e.to_string())?;
            let content_type: String = row.get(1).map_err(|e| e.to_string())?;
            let html_raw: Option<String> = row.get(2).map_err(|e| e.to_string()).unwrap_or(None);
            let html_content = html_raw.map(|v| self.maybe_decrypt_text(&v));
            Ok(Some((self.maybe_decrypt_text(&content), content_type, html_content)))
        } else {
            Ok(None)
        }
    }

    pub fn search_filtered(
        &self,
        query: &str,
        limit: i32,
        content_type: Option<&str>,
        include_ocr: bool,
    ) -> Result<Vec<ClipboardEntry>, String> {
        let term = query.trim().to_lowercase();
        if term.is_empty() || limit <= 0 { return Ok(Vec::new()); }
        let my_gen = current_search_generation();
        let ocr_key = (include_ocr && matches!(content_type, None | Some("image")))
            .then(|| crate::services::image_ocr::search_key(query))
            .filter(|key| !key.is_empty());
        let sensitive_tags_sql = format!("({})", crate::database::SENSITIVE_TAGS.iter()
            .map(|t| format!("'{}'", t.replace('\'', "''")))
            .collect::<Vec<_>>().join(","));
        let not_sensitive = format!("NOT EXISTS (
            SELECT 1 FROM entry_tags se WHERE se.entry_id = ch.id
            AND se.tag COLLATE NOCASE IN {sensitive_tags_sql}
        )");
        // Portable builds search ordinary content directly. OCR is never
        // matched for a sensitive entry in either build.
        let plain_guard = if cfg!(feature = "portable") { "1" } else { not_sensitive.as_str() };

        // Normalization can turn a long query into fewer than three OCR
        // characters. Choose the two trigram lookups independently, and
        // use literal substring checks (including '%' and '_') otherwise.
        let search_rows = |use_fts: bool| {
            let phrase = build_fts_match(&term).filter(|_| use_fts);
            let ocr_phrase = ocr_key.as_deref().and_then(build_fts_match).filter(|_| use_fts);
            let content_match = if phrase.is_some() {
                "ch.id IN (SELECT rowid FROM clipboard_fts WHERE clipboard_fts MATCH ?4)"
            } else {
                "(ch.content NOT LIKE 'data:%' AND instr(lower(substr(ch.content, 1, 100000)), ?4) > 0)
                 OR instr(lower(ch.source_file_path), ?4) > 0
                 OR instr(lower(ch.source_app), ?4) > 0"
            };
            let ocr_match = if ocr_phrase.is_some() {
                "image_ocr_fts MATCH ?5"
            } else {
                "instr(search_text, ?5) > 0"
            };
            let sql = format!(
                "SELECT {SEARCH_SELECT_COLS}
                 FROM clipboard_history ch
                 WHERE (?2 IS NULL OR ch.content_type = ?2)
                   AND {plain_guard}
                   AND (
                     {content_match}
                     OR EXISTS (SELECT 1 FROM entry_tags et
                                WHERE et.entry_id = ch.id AND instr(lower(et.tag), ?1) > 0)
                     OR (?5 IS NOT NULL AND ch.content_type = 'image'
                         AND ch.id IN (SELECT rowid FROM image_ocr_fts WHERE {ocr_match})
                         AND NOT EXISTS (SELECT 1 FROM entry_tags ot WHERE ot.entry_id = ch.id
                                         AND ot.tag COLLATE NOCASE IN ('sensitive', '密码', 'password')))
                   )
                 ORDER BY {HISTORY_ORDER}
                 LIMIT ?3"
            );
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            run_search_query(&conn, &sql, params![
                &term, content_type, limit,
                phrase.as_deref().unwrap_or(&term),
                ocr_phrase.as_deref().or(ocr_key.as_deref()),
            ])
        };
        let raw_rows = search_rows(true).or_else(|_| search_rows(false))?;
        if is_search_stale(my_gen) {
            return Ok(Vec::new());
        }

        #[cfg(feature = "portable")]
        {
            Ok(raw_rows.into_iter().map(|r| self.search_raw_row_to_entry(r)).collect())
        }

        #[cfg(not(feature = "portable"))]
        {
            let mut results: Vec<ClipboardEntry> = Vec::new();
            let mut seen: HashSet<i64> = HashSet::new();
            for raw in raw_rows {
                let entry = self.search_raw_row_to_entry(raw);
                if seen.insert(entry.id) {
                    results.push(entry);
                }
            }

            // Read 500 rows at a time and release the lock while decrypting
            // so paste operations can slip in between batches.
            {
                let mut cursor = (i32::MAX, i64::MAX, i64::MAX, i64::MAX);
                // Even a full plaintext page can be outranked by a pinned
                // sensitive result. Only inspect rows above that page's tail.
                let floor = results.get(limit as usize - 1)
                    .map(|e| (e.is_pinned as i32, e.pinned_order, e.timestamp, e.id))
                    .unwrap_or((-1, 0, 0, 0));
                let max_results = results.len() + limit as usize;
                let batch_size: i32 = 500;
                let enc_like = format!("{}%", ENCRYPT_PREFIX);
                let sql_sensitive = format!(
                    "SELECT {cols}
                     FROM clipboard_history ch
                     WHERE (
                         EXISTS (
                             SELECT 1 FROM entry_tags se
                             WHERE se.entry_id = ch.id
                               AND se.tag COLLATE NOCASE IN {tags}
                         )
                         OR ch.content LIKE ?1
                         OR ch.preview LIKE ?1
                         OR ch.html_content LIKE ?1
                     )
                       AND (?2 IS NULL OR ch.content_type = ?2)
                       AND (ch.is_pinned, ch.pinned_order, ch.timestamp, ch.id) < (?3, ?4, ?5, ?6)
                       AND (ch.is_pinned, ch.pinned_order, ch.timestamp, ch.id) > (?7, ?8, ?9, ?10)
                     ORDER BY {HISTORY_ORDER}
                     LIMIT ?11",
                    cols = SEARCH_SELECT_COLS,
                    tags = sensitive_tags_sql
                );

                loop {
                    if is_search_stale(my_gen) {
                        break;
                    }

                    let batch_raw: Vec<SearchRawRow> = {
                        let conn = self.conn.lock().map_err(|e| e.to_string())?;
                        run_search_query(
                            &conn,
                            &sql_sensitive,
                            params![enc_like, content_type, cursor.0, cursor.1, cursor.2, cursor.3,
                                floor.0, floor.1, floor.2, floor.3, batch_size],
                        )?
                    };

                    if batch_raw.is_empty() {
                        break;
                    }

                    if let Some(last) = batch_raw.last() {
                        cursor = (last.7, last.11, last.5, last.0);
                    }

                    for raw in batch_raw {
                        let entry = self.search_raw_row_to_entry(raw);
                        let matches = entry.searchable_text().to_lowercase().contains(&term)
                            || entry.source_file_path.as_deref().is_some_and(|p| p.to_lowercase().contains(&term))
                            || entry.source_app.to_lowercase().contains(&term)
                            || entry
                                .tags
                                .iter()
                                .any(|t| t.to_lowercase().contains(&term));

                        if matches && seen.insert(entry.id) {
                            results.push(entry);
                            if results.len() >= max_results {
                                break;
                            }
                        }
                    }

                    if results.len() >= max_results {
                        break;
                    }
                }
            }

            results.sort_by_key(history_order);
            if results.len() > limit as usize {
                results.truncate(limit as usize);
            }
            Ok(results)
        }
    }
}

impl SqliteClipboardRepository {
    /// The list resolves screenshot thumbnails by ID; callers of get_history
    /// still receive the full payload, as do copy, hover and drag by ID.
    pub fn get_history_list(&self, limit: i32, offset: i32, content_type: Option<&str>) -> Result<Vec<ClipboardEntry>, String> {
        self.history_page(limit, offset, content_type, true)
    }

    fn history_page(&self, limit: i32, offset: i32, content_type: Option<&str>, for_list: bool) -> Result<Vec<ClipboardEntry>, String> {
        let columns = if for_list {
            SEARCH_SELECT_COLS
        } else {
            "ch.id, ch.content_type, ch.content, ch.html_content, ch.source_app, ch.timestamp,
             ch.preview, ch.is_pinned, ch.tags, ch.use_count, ch.is_external, ch.pinned_order,
             ch.source_app_path, ch.source_file_path"
        };
        let filter = if content_type.is_some() { "WHERE ch.content_type = ?3" } else { "" };
        let sql = format!("SELECT {columns} FROM clipboard_history ch {filter}
                           ORDER BY {HISTORY_ORDER}
                           LIMIT ?1 OFFSET ?2");
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut history = Vec::new();
        #[cfg(not(feature = "portable"))]
        let mut repairs = Vec::new();
        {
            let mut statement = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mut rows = match content_type {
                Some(kind) => statement.query(params![limit, offset, kind]),
                None => statement.query(params![limit, offset]),
            }.map_err(|e| e.to_string())?;

            while let Some(row) = rows.next().map_err(|e| e.to_string())? {
                let raw = map_search_row(row).map_err(|e| e.to_string())?;
                // Preserve the existing lazy encryption repair without keeping
                // duplicate raw content strings alive for the whole page.
                #[cfg(not(feature = "portable"))]
                let (content_encrypted, preview_encrypted, html_encrypted) = (
                    raw.2.starts_with(ENCRYPT_PREFIX),
                    raw.6.starts_with(ENCRYPT_PREFIX),
                    raw.3.as_ref().map(|h| h.starts_with(ENCRYPT_PREFIX)),
                );
                let mut entry = self.search_raw_row_to_entry(raw);
                #[cfg(not(feature = "portable"))]
                {
                    let sensitive = has_sensitive_tag(&entry.tags);
                    if sensitive != content_encrypted || sensitive != preview_encrypted
                        || html_encrypted.is_some_and(|encrypted| sensitive != encrypted)
                    {
                        repairs.push((entry.id, sensitive));
                    }
                }
                // A sensitive data URL can only be identified after decryption.
                // Drop it here, before the next row, retaining SVG and paths.
                if for_list && !entry.is_external && entry.content_type == "image"
                    && starts_with_ci(&entry.content, "data:image/")
                    && !starts_with_ci(&entry.content, "data:image/svg")
                {
                    entry.content = String::new();
                }
                history.push(entry);
            }
        }
        #[cfg(not(feature = "portable"))]
        for (id, encrypt) in repairs {
            if encrypt {
                let _ = self.encrypt_entry_with_conn(&conn, id);
            } else {
                let _ = self.decrypt_entry_with_conn(&conn, id);
            }
        }
        drop(conn);
        for entry in history.iter_mut().filter(|e| e.is_external) {
            let path = entry.content.lines().next().unwrap_or(&entry.content);
            entry.file_preview_exists = std::path::Path::new(path.strip_prefix("file://").unwrap_or(path)).exists();
        }
        Ok(history)
    }
}

impl ClipboardRepository for SqliteClipboardRepository {
    fn save(&self, entry: &ClipboardEntry, data_dir: Option<&std::path::Path>) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.save_with_conn(&conn, entry, data_dir)
    }

    fn get_history(&self, limit: i32, offset: i32, content_type: Option<&str>) -> Result<Vec<ClipboardEntry>, String> {
        self.history_page(limit, offset, content_type, false)
    }

    fn search(&self, query: &str, limit: i32) -> Result<Vec<ClipboardEntry>, String> {
        self.search_filtered(query, limit, None, true)
    }

    fn delete(&self, id: i64, data_dir: Option<&std::path::Path>) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.delete_with_conn(&conn, id, data_dir)
    }

    fn clear(&self, _data_dir: Option<&std::path::Path>) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        // Delete all unpinned items without tags.
        conn.execute(
            "DELETE FROM clipboard_history 
             WHERE is_pinned = 0 
               AND NOT EXISTS (SELECT 1 FROM entry_tags WHERE entry_id = clipboard_history.id)",
            [],
        ).map_err(|e| e.to_string())?;

        // VACUUM to reclaim space
        let _ = conn.execute_batch("VACUUM;");
        Ok(())
    }

    fn get_count(&self) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare("SELECT COUNT(*) FROM clipboard_history").map_err(|e| e.to_string())?;
        let count: i64 = stmt.query_row([], |row| row.get(0)).map_err(|e| e.to_string())?;
        Ok(count)
    }

    fn increment_use_count(&self, id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET use_count = use_count + 1 WHERE id = ?",
            params![id],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn touch_entry(&self, id: i64, timestamp: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET timestamp = ? WHERE id = ?",
            params![timestamp, id],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn update_pinned_order(&self, session: &SessionHistory, orders: Vec<(i64, i64)>) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        self.update_pinned_order_with_conn(&tx, &orders)?;
        let mut items = session.0.lock().map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        for entry in items.iter_mut().filter(|e| e.is_pinned) {
            if let Some((_, rank)) = orders.iter().find(|(id, _)| *id == entry.id) {
                entry.pinned_order = *rank;
            }
        }
        Ok(())
    }

    fn get_entry_by_id(&self, id: i64) -> Result<Option<ClipboardEntry>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.get_entry_by_id_with_conn(&conn, id)
    }

    fn get_entry_by_content(&self, content: &str, content_type: Option<&str>) -> Result<Option<i64>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.find_by_content_with_conn(&conn, content, content_type)
    }

    fn update_entry_content(&self, id: i64, content: &str, preview: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.update_entry_content_with_conn(&conn, id, content, preview)
    }

    fn get_entry_content(&self, id: i64) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare("SELECT content FROM clipboard_history WHERE id = ?").map_err(|e| e.to_string())?;
        let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
        if let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let content: String = row.get(0).map_err(|e| e.to_string())?;
            Ok(Some(self.maybe_decrypt_text(&content)))
        } else {
            Ok(None)
        }
    }

    fn get_entry_content_full(&self, id: i64) -> Result<Option<(String, String)>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.get_entry_content_full_with_conn(&conn, id)
    }

    fn get_entry_content_with_html(&self, id: i64) -> Result<Option<(String, String, Option<String>)>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        self.get_entry_content_with_html_with_conn(&conn, id)
    }
}

#[cfg(test)]
mod promotion_tests {
    use super::*;

    fn repository() -> SqliteClipboardRepository {
        let conn = Connection::open_in_memory().unwrap();
        super::super::migrations::run_migrations(&conn).unwrap();
        conn.execute_batch("
            INSERT INTO clipboard_history
                (id, content_type, content, source_app, preview, use_count, timestamp, is_pinned, pinned_order)
            VALUES (1,'text','card one',   'test','one',   3,1,1,5),
                   (2,'text','card two',   'test','two',   4,2,1,4),
                   (3,'text','card three', 'test','three', 5,3,0,0),
                   (4,'text','card four',  'test','four',  6,4,0,0),
                   (5,'text','card five',  'test','five',  7,5,0,0);
        ").unwrap();
        SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)))
    }

    #[test]
    fn actions_and_pin_changes_only_move_the_target_to_its_group_head() {
        let repo = repository();
        let session = SessionHistory::default();
        let ids = || repo.get_history_list(10, 0, None).unwrap().into_iter().map(|e| e.id).collect::<Vec<_>>();
        let (pin, _) = repo.promote_entry(&session, 2, None, true).unwrap();
        assert_eq!((pin.pinned_order, pin.timestamp), (6, 2));
        assert_eq!(ids(), [2, 1, 5, 4, 3]);
        assert_eq!(repo.search("card", 1).unwrap()[0].id, 2);
        let (normal, _) = repo.promote_entry(&session, 3, None, true).unwrap();
        assert_eq!(ids(), [2, 1, 3, 5, 4]);
        let (unpinned, _) = repo.promote_entry(&session, 1, Some(false), true).unwrap();
        assert!(unpinned.timestamp > normal.timestamp);
        assert_eq!(unpinned.pinned_order, 0);
        assert_eq!(ids(), [2, 1, 3, 5, 4]);
        repo.promote_entry(&session, 3, Some(true), true).unwrap();
        assert_eq!(ids(), [3, 2, 1, 5, 4]);
        let entry = repo.get_entry_by_id(3).unwrap().unwrap();
        assert_eq!((entry.content.as_str(), entry.use_count), ("card three", 5));
    }

    #[test]
    fn disabled_promotion_keeps_original_time_across_pin_and_unpin() {
        let repo = repository();
        let session = SessionHistory::default();
        let (pin, _) = repo.promote_entry(&session, 4, Some(true), false).unwrap();
        assert_eq!((pin.is_pinned, pin.pinned_order, pin.timestamp), (true, 6, 4));
        let (normal, _) = repo.promote_entry(&session, 4, Some(false), false).unwrap();
        assert_eq!((normal.is_pinned, normal.pinned_order, normal.timestamp), (false, 0, 4));
        let history = repo.get_history_list(10, 0, None).unwrap();
        assert_eq!(history.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 5, 4, 3]);
        assert_eq!((history[3].timestamp, history[3].use_count), (4, 6));
    }

    #[test]
    fn temporary_moves_stay_in_memory_and_pinning_remaps_only_after_commit() {
        let repo = repository();
        let session = SessionHistory::default();
        let mut temp = repo.get_entry_by_id(4).unwrap().unwrap();
        temp.id = -1;
        temp.timestamp = now_ms() + 60_000;
        session.0.lock().unwrap().push_back(temp);
        let (moved, _) = repo.promote_entry(&session, 5, None, true).unwrap();
        let (temporary, _) = repo.promote_entry(&session, -1, None, true).unwrap();
        assert!(temporary.timestamp > moved.timestamp);
        assert_eq!(repo.get_count().unwrap(), 5);
        repo.conn.lock().unwrap().execute_batch("
            CREATE TRIGGER fail_pin BEFORE UPDATE OF is_pinned ON clipboard_history
            BEGIN SELECT RAISE(ABORT, 'test failure'); END;
        ").unwrap();
        assert!(repo.promote_entry(&session, -1, Some(true), false).is_err());
        assert_eq!(repo.get_count().unwrap(), 5);
        assert_eq!(session.0.lock().unwrap()[0].id, -1);
        repo.conn.lock().unwrap().execute_batch("DROP TRIGGER fail_pin").unwrap();
        let (pin, _) = repo.promote_entry(&session, -1, Some(true), false).unwrap();
        assert!(pin.id > 0 && pin.is_pinned);
        let first = repo.get_history_list(1, 0, None).unwrap().remove(0);
        assert_eq!((first.id, first.use_count, first.pinned_order), (pin.id, 6, 6));
        assert!(repo.promote_entry(&session, -1, None, true).is_err());
        repo.update_pinned_order(&session, vec![(pin.id, 2)]).unwrap();
        assert_eq!(session.0.lock().unwrap()[0].pinned_order, 2);
        let (unpinned, _) = repo.promote_entry(&session, pin.id, Some(false), false).unwrap();
        assert_eq!(unpinned.timestamp, temporary.timestamp);
        let items = session.0.lock().unwrap();
        assert_eq!((items[0].id, items[0].is_pinned, items[0].timestamp), (pin.id, false, unpinned.timestamp));
    }
}
