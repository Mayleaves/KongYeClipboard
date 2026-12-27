//! The HTML comment is private clipboard metadata, never part of pasted HTML.

const KEY: &str = "KongYeClipboard_RICH_IMAGE:";
// Older databases and synced records can still contain this key.
const LEGACY_KEY: &str = "WINPASTE_RICH_IMAGE:";

pub(crate) fn attach_rich_image_fallback(html: &str, payload: &str) -> String {
    format!("{}\n<!--{KEY}{payload}-->", html.trim_end())
}

fn markers(html: &str) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    let mut offset = 0;
    html.split_inclusive("-->").filter_map(move |part| {
        let start = offset;
        offset += part.len();
        let (before, comment) = part.strip_suffix("-->")?.rsplit_once("<!--")?;
        let payload = comment.strip_prefix(KEY).or_else(|| comment.strip_prefix(LEGACY_KEY))?;
        Some((start + before.len()..offset, payload.trim()))
    })
}

pub(crate) fn rich_image_payload(html: &str) -> Option<&str> {
    markers(html).map(|(_, payload)| payload).filter(|s| !s.is_empty()).last()
}

pub(crate) fn split_rich_html_and_image_fallback(html: &str) -> (String, Option<String>) {
    let mut pos = 0;
    let mut clean = String::new();
    let mut last = None;
    for (marker, payload) in markers(html) {
        clean.push_str(&html[pos..marker.start]);
        pos = marker.end;
        if !payload.is_empty() {
            last = Some(payload);
        }
    }
    if pos == 0 {
        return (html.to_owned(), None);
    }
    clean.push_str(&html[pos..]);
    (clean.trim().to_owned(), last.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_records_use_the_current_key() {
        let html = attach_rich_image_fallback("<b>图</b> ", "data:image/png;base64,AA==");
        assert_eq!(html, "<b>图</b>\n<!--KongYeClipboard_RICH_IMAGE:data:image/png;base64,AA==-->");
        assert_eq!(rich_image_payload(&html), Some("data:image/png;base64,AA=="));
    }

    #[test]
    fn old_and_mixed_records_keep_last_image_and_strip_private_comments() {
        let old = format!("<b>图</b><!--{LEGACY_KEY} old.png -->");
        assert_eq!(rich_image_payload(&old), Some("old.png"));
        assert_eq!(split_rich_html_and_image_fallback(&old), ("<b>图</b>".into(), Some("old.png".into())));
        let both = format!("{old}<!--keep--><!--{KEY}new.png--><!--{LEGACY_KEY} -->正文");
        assert_eq!(rich_image_payload(&both), Some("new.png"));
        assert_eq!(split_rich_html_and_image_fallback(&both), ("<b>图</b><!--keep-->正文".into(), Some("new.png".into())));
    }

    #[test]
    fn unrelated_and_incomplete_comments_are_preserved() {
        let html = format!(" <!--keep--> hello <!--{KEY}unfinished");
        assert_eq!(rich_image_payload(&html), None);
        assert_eq!(split_rich_html_and_image_fallback(&html), (html, None));
    }
}
