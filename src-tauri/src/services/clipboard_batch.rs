use super::{clipboard::derive_rich_text_content, clipboard_drag::checked_file_paths, clipboard_ops};
use crate::app_state::SessionHistory;
use crate::database::{is_text_type, DbState};
use std::collections::HashSet;
use tauri::State;

// A selection is ordered and unique. A queue can still contain the same id
// more than once when it comes from separate user actions.
pub(super) fn selection_ids(mut ids: Vec<i64>) -> Result<Vec<i64>, String> {
    if ids.is_empty() {
        return Err("BATCH_EMPTY".into());
    }
    if ids.contains(&0) {
        return Err("BATCH_MISSING".into());
    }
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(*id));
    Ok(ids)
}

type Payload = (String, String, Option<String>);

fn selection_payload(
    ids: &[i64],
    mut load: impl FnMut(i64) -> Result<Option<Payload>, String>,
) -> Result<Payload, String> {
    let mut parts = Vec::with_capacity(ids.len());
    let mut combined_kind = None;
    for &id in ids {
        let (mut content, kind, html) = load(id)
            .map_err(|_| "BATCH_READ_FAILED")?
            .ok_or("BATCH_MISSING")?;
        if kind == "rich_text" {
            content = derive_rich_text_content(&content, html.as_deref());
        }
        if ids.len() == 1 {
            return Ok((content, kind, html));
        }

        let group = match kind.as_str() {
            t if is_text_type(t) => "text",
            "file" | "video" => "file",
            _ => return Err("BATCH_INCOMPATIBLE".into()),
        };
        if combined_kind.replace(group).is_some_and(|previous| previous != group) {
            return Err("BATCH_INCOMPATIBLE".into());
        }
        if group == "file" && content.trim().is_empty() {
            return Err("BATCH_FILE_MISSING".into());
        }
        parts.push(content);
    }
    let kind = combined_kind.ok_or("BATCH_EMPTY")?;
    let separator = if kind == "file" { "\n" } else { "\r\n" };
    Ok((parts.join(separator), kind.into(), None))
}

#[tauri::command]
pub async fn copy_clipboard_entries(
    state: State<'_, DbState>,
    session: State<'_, SessionHistory>,
    item_ids: Vec<i64>,
) -> Result<(), String> {
    let ids = selection_ids(item_ids)?;
    // Resolve full entries in one snapshot. Release history locks before any
    // filesystem access, clipboard I/O or await.
    let (mut content, kind, html) = {
        let conn = state.conn.lock().map_err(|_| "BATCH_READ_FAILED")?;
        let entries = session.0.lock().map_err(|_| "BATCH_READ_FAILED")?;
        selection_payload(&ids, |id| {
            if id < 0 {
                Ok(entries.iter().find(|e| e.id == id)
                    .map(|e| (e.content.clone(), e.content_type.clone(), e.html_content.clone())))
            } else {
                state.repo.get_entry_content_with_html_with_conn(&conn, id)
            }
        })?
    };
    let image_path = kind == "image" && !content.starts_with("data:")
        && (content.starts_with("file://") || std::path::Path::new(&content).is_absolute());
    if matches!(kind.as_str(), "file" | "video") || image_path {
        content = checked_file_paths(&content).map_err(|_| "BATCH_FILE_MISSING")?.join("\n");
    }
    clipboard_ops::prepare_clipboard_payload(&content, &kind, html.as_deref(), html.is_some())
        .await
        .map_err(|_| "BATCH_COPY_FAILED".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(content: &str, kind: &str) -> Result<Option<Payload>, String> {
        Ok(Some((content.into(), kind.into(), None)))
    }

    #[test]
    fn selection_order_includes_session_items_and_only_deduplicates_ids() {
        let ids = selection_ids(vec![9, -2, 9, 7, -2]).unwrap();
        assert_eq!(ids, [9, -2, 7]);
        let long = "x".repeat(3000);
        let combined = selection_payload(&ids, |id| match id {
            9 => payload(&long, "code"),
            -2 => Ok(Some(("".into(), "rich_text".into(), Some("<b>hello</b>".into())))),
            _ => payload("hello", "text"),
        }).unwrap();
        assert_eq!(combined, (format!("{long}\r\nhello\r\nhello"), "text".into(), None));
        assert_eq!(selection_ids(vec![]).unwrap_err(), "BATCH_EMPTY");
        assert_eq!(selection_ids(vec![1, 0]).unwrap_err(), "BATCH_MISSING");
    }

    #[test]
    fn single_rich_entry_retains_html_and_files_keep_all_paths() {
        let rich = ("a".to_string(), "rich_text".to_string(), Some("<b>a</b>".to_string()));
        assert_eq!(selection_payload(&[1], |_| Ok(Some(rich.clone()))).unwrap(), rich);
        let files = selection_payload(&[3, 2], |id| match id {
            3 => payload("a\nb", "file"),
            _ => payload("c", "video"),
        }).unwrap();
        assert_eq!(files, ("a\nb\nc".into(), "file".into(), None));
    }

    #[test]
    fn incompatible_or_expired_selections_never_produce_partial_payloads() {
        for (left, right) in [("image", "image"), ("text", "file"), ("video", "image")] {
            let result = selection_payload(&[1, 2], |id| payload("a", if id == 1 { left } else { right }));
            assert_eq!(result.unwrap_err(), "BATCH_INCOMPATIBLE");
        }
        let missing = selection_payload(&[1, 2], |id| if id == 1 { payload("a", "text") } else { Ok(None) });
        assert_eq!(missing.unwrap_err(), "BATCH_MISSING");
    }
}
