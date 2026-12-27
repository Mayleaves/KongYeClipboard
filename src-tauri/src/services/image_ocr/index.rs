//! Index only embedded clipboard images. Never follow a file path in the background.
use super::{recognize, ImageOcr, Status, OCR_SLOT};
use crate::app_state::SessionHistory;
use crate::database::DbState;
use crate::infrastructure::repository::settings_repo::SettingsRepository;
use rusqlite::{params, Connection, OptionalExtension};
use std::{sync::mpsc, thread, time::Duration};
use tauri::{AppHandle, Emitter, Manager};

// Windows OCR can separate individual Chinese characters with spaces. Keep
// original line breaks in raw_text for the preview and normalize only the index.
pub fn search_key(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

pub(super) fn language(db: &DbState) -> String {
    db.settings_repo.get("app.language").ok().flatten().unwrap_or_else(|| "zh".into())
}

fn read_result(conn: &Connection, id: i64, lang: &str) -> rusqlite::Result<Option<ImageOcr>> {
    conn.query_row(
        "SELECT raw_text, width, height FROM image_ocr_fts WHERE rowid = ? AND language = ?",
        params![id, lang],
        |row| Ok(ImageOcr {
            text: row.get(0)?,
            width: row.get(1)?,
            height: row.get(2)?,
            status: Status::Ok,
        }),
    ).optional()
}

pub(super) fn cached(db: &DbState, id: i64, lang: &str) -> Option<ImageOcr> {
    let conn = db.conn.lock().ok()?;
    read_result(&conn, id, lang).ok().flatten()
}

// Check both tag representations, since edits to normalized tags and the JSON
// cache can occur before encryption. Recheck the exact pixels on write: a row
// can be deleted, edited, or replaced with the same SQLite id during recognition.
const ELIGIBLE: &str = "ch.content_type = 'image' AND ch.is_external = 0
    AND json_valid(ch.tags)
    AND NOT EXISTS (SELECT 1 FROM json_each(ch.tags) WHERE value COLLATE NOCASE IN ('sensitive', '密码', 'password'))
    AND NOT EXISTS (SELECT 1 FROM entry_tags et WHERE et.entry_id = ch.id
                    AND et.tag COLLATE NOCASE IN ('sensitive', '密码', 'password'))";

fn store_result(conn: &Connection, id: i64, source: &str, lang: &str, result: &ImageOcr) -> rusqlite::Result<bool> {
    if result.status != Status::Ok || !source.starts_with("data:image/") {
        return Ok(false);
    }
    let changed = conn.execute(
        &format!("INSERT OR REPLACE INTO image_ocr_fts(rowid, search_text, raw_text, width, height, language)
                  SELECT ch.id, ?2, ?3, ?4, ?5, ?6 FROM clipboard_history ch
                  WHERE ch.id = ?1 AND ch.content = ?7 AND {ELIGIBLE}"),
        params![id, search_key(&result.text), result.text, result.width, result.height, lang, source],
    )?;
    Ok(changed != 0)
}

pub(super) fn publish(app: &AppHandle, id: i64, source: &str, lang: &str, result: &ImageOcr) {
    if result.status != Status::Ok || !source.starts_with("data:image/") {
        return;
    }
    let changed = if id < 0 {
        app.state::<SessionHistory>().store_ocr(id, source, search_key(&result.text))
    } else {
        let db = app.state::<DbState>();
        let Ok(conn) = db.conn.lock() else { return };
        match store_result(&conn, id, source, lang, result) {
            Ok(changed) => changed,
            Err(err) => {
                crate::error!("Failed to save screenshot index for id={}: {}", id, err);
                false
            }
        }
    };
    if changed {
        // Never broadcast recognized text or the source image.
        let _ = app.emit("clipboard-ocr-indexed", ());
    }
}

fn missing(conn: &Connection, lang: &str) -> rusqlite::Result<Vec<i64>> {
    // Read ids only, newest last so the worker pops the latest captures first.
    let mut statement = conn.prepare(
        "SELECT ch.id FROM clipboard_history ch WHERE ch.content_type = 'image' AND ch.is_external = 0
         AND NOT EXISTS (SELECT 1 FROM image_ocr_fts WHERE rowid = ch.id AND language = ?)
         ORDER BY ch.id"
    )?;
    let rows = statement.query_map([lang], |row| row.get(0))?;
    rows.collect()
}

fn pending_source(conn: &Connection, id: i64, lang: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        &format!("SELECT ch.content FROM clipboard_history ch WHERE ch.id = ?1 AND {ELIGIBLE}
                  AND NOT EXISTS (SELECT 1 FROM image_ocr_fts WHERE rowid = ?1 AND language = ?2)"),
        params![id, lang],
        |row| row.get(0),
    ).optional()
}

enum Job {
    Refresh,
    Image(i64),
}
struct IndexQueue(mpsc::Sender<Job>);

pub fn enqueue(app: &AppHandle, id: i64) {
    if let Some(queue) = app.try_state::<IndexQueue>() {
        let _ = queue.0.send(Job::Image(id));
    }
}

pub fn refresh_index(app: &AppHandle) {
    if let Some(queue) = app.try_state::<IndexQueue>() {
        let _ = queue.0.send(Job::Refresh);
    }
}

pub fn start_indexer(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    app.manage(IndexQueue(tx));
    refresh_index(app);
    let app = app.clone();
    thread::spawn(move || {
        let db = app.state::<DbState>();
        let session = app.state::<SessionHistory>();
        let mut backlog = Vec::new();
        loop {
            // Only IDs wait in the queue. New captures take priority over the
            // startup backlog, and manual OCR shares the same single permit.
            let job = rx.try_recv().ok().or_else(|| backlog.pop().map(Job::Image))
                .or_else(|| rx.recv().ok());
            let Some(job) = job else { break };
            let lang = language(&db);
            let id = match job {
                Job::Refresh => {
                    backlog = missing(&db.conn.lock().unwrap(), &lang).unwrap_or_else(|err| {
                        crate::error!("Failed to load pending screenshot ids: {}", err);
                        Vec::new()
                    });
                    let entries = session.0.lock().unwrap();
                    backlog.extend(entries.iter().filter(|e| e.id < 0 && e.content_type == "image").map(|e| e.id));
                    continue;
                }
                Job::Image(id) => id,
            };

            let Ok(permit) = tauri::async_runtime::block_on(OCR_SLOT.acquire()) else { break };
            let source = if id < 0 {
                session.0.lock().unwrap().iter()
                    .find(|e| e.id == id && e.content_type == "image" && !super::is_private(&e.tags))
                    .map(|e| e.content.clone())
            } else {
                pending_source(&db.conn.lock().unwrap(), id, &lang).unwrap_or_else(|err| {
                    crate::error!("Failed to load screenshot for id={}: {}", id, err);
                    None
                })
            };
            let Some(source) = source.filter(|s| s.starts_with("data:image/")) else { continue };
            // No database or session lock held while decoding or calling WinRT.
            let result = recognize(&source, Some(&lang));
            publish(&app, id, &source, &lang, &result);
            drop(permit);
            thread::sleep(Duration::from_millis(80));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repository::{
        clipboard_repo::{ClipboardRepository, SqliteClipboardRepository},
        migrations::run_migrations,
    };
    use std::sync::{Arc, Mutex};

    fn history(source: &str) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        conn.execute(
            "INSERT INTO clipboard_history(id,content_type,content,source_app,timestamp,preview)
             VALUES(10,'image',?,'Capture',1,'preview')",
            [source],
        ).unwrap();
        conn
    }

    #[test]
    fn backfill_and_search_screenshot() {
        let (source, expected) = match std::env::var("KongYeClipboard_OCR_TEST_IMAGE") {
            Ok(path) => {
                use base64::Engine;
                let png = base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).unwrap());
                (format!("data:image/png;base64,{png}"), std::env::var("KongYeClipboard_OCR_SEARCH_TERM").ok())
            }
            Err(_) => ("data:image/png;base64,sample".to_owned(), None),
        };
        let conn = history(&source);
        assert_eq!(missing(&conn, "zh").unwrap(), vec![10]);
        let data = pending_source(&conn, 10, "zh").unwrap().unwrap();
        let result = if std::env::var_os("KongYeClipboard_OCR_TEST_IMAGE").is_some() {
            recognize(&data, Some("zh"))
        } else {
            ImageOcr { text: "会 议\n纪 要 2026".into(), width: 400, height: 100, status: Status::Ok }
        };
        assert_eq!(result.status, Status::Ok);
        assert!(store_result(&conn, 10, &data, "zh", &result).unwrap());
        let cached = read_result(&conn, 10, "zh").unwrap().unwrap();
        assert_eq!((cached.width, cached.height), (result.width, result.height));
        assert_eq!(cached.text, result.text);
        assert!(missing(&conn, "zh").unwrap().is_empty());
        assert!(pending_source(&conn, 10, "zh").unwrap().is_none());
        assert_eq!(missing(&conn, "en").unwrap(), vec![10]);
        let query = expected.unwrap_or_else(|| search_key(&result.text).chars().take(5).collect());
        let repo = SqliteClipboardRepository::new(Arc::new(Mutex::new(conn)));
        let results = repo.search_filtered(&query, 20, Some("image"), true).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, 10);
        assert!(results[0].content.is_empty());
        assert_eq!(repo.get_entry_content(10).unwrap().unwrap(), source);
    }

    #[test]
    fn late_results_cannot_restore_deleted_changed_or_private_images() {
        let source = "data:image/png;base64,old";
        let result = ImageOcr { text: "sample".into(), width: 1, height: 1, status: Status::Ok };
        for change in [
            "UPDATE clipboard_history SET tags = '[\"Sensitive\"]'",
            "INSERT INTO entry_tags(entry_id, tag) VALUES (10, '密码')",
            "INSERT INTO entry_tags(entry_id, tag) VALUES (10, 'Password')",
            "UPDATE clipboard_history SET content = 'data:image/png;base64,new'",
            "DELETE FROM clipboard_history",
        ] {
            let conn = history(source);
            conn.execute(change, []).unwrap();
            assert!(!store_result(&conn, 10, source, "zh", &result).unwrap());
            assert!(read_result(&conn, 10, "zh").unwrap().is_none());
        }
    }
}
