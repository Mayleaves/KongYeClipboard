use regex::Regex;
use std::sync::OnceLock;

/// Merge only paragraph wraps in text already identified as coming from a PDF.
/// Copy untouched spans verbatim, including mixed line endings and blank lines.
pub(super) fn merge_pdf_lines(text: &str) -> Option<String> {
    if !text.contains(['\r', '\n']) { return None; }
    static BREAKS: OnceLock<Regex> = OnceLock::new();
    let mut breaks = BREAKS.get_or_init(|| Regex::new(r"\r\n?|\n").unwrap())
        .find_iter(text).peekable();
    let mut output = String::new();
    let (mut start, mut copied) = (0, 0);
    let mut fenced = false;
    while let Some(br) = breaks.next() {
        let left = &text[start..br.start()];
        let end = breaks.peek().map_or(text.len(), |next| next.start());
        let right = &text[br.end()..end];
        if is_fence(left) {
            fenced = !fenced;
        } else if !fenced && !is_fence(right) {
            if let Some((prefix, separator)) = join(left, right) {
                output.push_str(&text[copied..start + prefix.len()]);
                output.push_str(separator);
                copied = br.end() + (right.len() - right.trim_start().len());
            }
        }
        start = br.end();
    }
    if copied == 0 { return None; }
    output.push_str(&text[copied..]);
    Some(output)
}

fn is_fence(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("```") || line.starts_with("~~~") || line == "$$"
}

fn structured(line: &str) -> bool {
    if line.trim().is_empty() || line.contains("  ") || line.contains(['\t', '\u{3000}', '\x0c']) {
        return true;
    }
    static STRUCTURE: OnceLock<Regex> = OnceLock::new();
    STRUCTURE.get_or_init(|| Regex::new(r"(?x)
        ^(?:[-+*•●○▪◦◆■►①-⑳>＃\#] | [–—]\s | \[ [0-9]+ \]
            | [（(] [0-9A-Za-z一二三四五六七八九十]+ [）)]
            | (?:[0-9]+(?:\.[0-9]+)*|[A-Za-z]|[一二三四五六七八九十]+)[.)）、．]
            | [0-9]+(?:\.[0-9]+)*(?:\s|$) | 第[零一二三四五六七八九十百0-9]+[章节篇条卷]
            | (?i:chapter|section|figure|table)\s+[0-9IVX]+ | (?:图|表)\s*\d+
            | (?:标题|摘要|目录|引言|概述|结论|参考文献|Abstract|Introduction|References)$)
        | :// | (?i:www\.|[a-z0-9-]+\.[a-z]{2,}\b) | @
        | [|│={}<>^∑∫√±×÷≤≥≠²³+*\\] | // | \s[/-]\s | [A-Za-z0-9_]\(
        | ^(?:const|let|var|def|class|import|return|fn|SELECT|FROM|WHERE)\s
    ").unwrap()).is_match(line.trim_start())
}

fn cjk(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' |
        '\u{f900}'..='\u{faff}' | '\u{ff01}'..='\u{ff60}' | '\u{20000}'..='\u{323af}')
}

fn join<'a>(left: &'a str, right: &str) -> Option<(&'a str, &'static str)> {
    let left = left.trim_end_matches(' ');
    if structured(left) || structured(right.trim_end_matches(' ')) { return None; }
    let right = right.trim_start();
    let first = right.chars().next()?;
    let last = left.chars().next_back()?;
    if left.trim_end_matches(['”', '’', '"', '」', '』', ')', '）'])
        .ends_with(['。', '！', '？', '；', '：', '…', '.', '!', '?', ';', ':']) {
        return None;
    }
    if first.is_uppercase() && left.split_whitespace().all(|w| w.starts_with(char::is_uppercase)) {
        return None; // A standalone title followed by the start of a paragraph.
    }
    if let Some(stem) = left.strip_suffix('\u{ad}') {
        return Some((stem, ""));
    }
    if let Some(stem) = left.strip_suffix(['-', '‐']) {
        if !stem.ends_with(char::is_alphabetic) || !first.is_alphabetic() { return None; }
        // Keep compounds such as state-of-the-art, well-known and X-ray.
        let word = stem.split_whitespace().next_back()?;
        let compound = word.contains(['-', '‐']) || !first.is_lowercase()
            || !stem.ends_with(char::is_lowercase) || matches!(word, "well" | "self" | "non" | "long" | "short");
        return Some((if compound { left } else { stem }, ""));
    }
    let tight = cjk(last) || cjk(first) || "([{".contains(last) || ",.;:!?%)]}".contains(first);
    Some((left, if tight { "" } else { " " }))
}

#[cfg(test)]
mod tests {
    use super::merge_pdf_lines;

    #[test]
    fn joins_chinese_and_english_without_normalizing_other_breaks() {
        let source = "这段中文从 PDF 复制，\r\n被拆成了\n多行。\r\n \r\nA line of \r English\ntext.\n";
        let expected = "这段中文从 PDF 复制，被拆成了多行。\r\n \r\nA line of English text.\n";
        assert_eq!(merge_pdf_lines(source).as_deref(), Some(expected));
        assert_eq!(merge_pdf_lines(expected), None);
    }

    #[test]
    fn joins_split_words_and_keeps_compound_hyphens() {
        let source = "An inter-\nnational confer\u{ad}\nence on well-\nknown state-of-the-\nart methods.";
        assert_eq!(merge_pdf_lines(source).as_deref(),
            Some("An international conference on well-known state-of-the-art methods."));
    }

    #[test]
    fn leaves_structured_lines_and_urls_alone() {
        for text in [
            "标题\n第一章 引言\n一、目的\n（1）说明\n② 标记\n• 项目\n- 最后一项",
            "Research Methods\nEach paragraph ends here.\nAnother one.",
            "1. Number one\n2) Number two\n    nested item\n\tindented",
            "姓名\t分数\n小王\t90\n姓名  分数\n小王  90\nA | B\nC | D",
            "fn main() {\n    print(42);\n}\nE = mc²\nx + y\nz = 1",
            "// sample code\n// next comment\nx+y\nx²\ny²\n\u{a0}\ncontent",
            "```text\nkeep this\nas written\n```\n$$\na + b\nc + d\n$$",
            "参考链接\nhttps://example.org/a-\nb?x=2\nwww.example.com\n正文",
            "无需修改", "\r\n\r\n", "",
        ] {
            assert_eq!(merge_pdf_lines(text), None, "{text:?}");
        }
    }

    #[test]
    fn keeps_paragraph_boundaries_and_indentation_between_merged_spans() {
        assert_eq!(merge_pdf_lines("这是正文的\n第一句。\n  另一个段落\n\n下文接着\n介绍。").as_deref(),
            Some("这是正文的第一句。\n  另一个段落\n\n下文接着介绍。"));
    }
}
