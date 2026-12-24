//! Formatting toolbar and styles menu (README 7.3), as plain-text edits.
//!
//! Each operation returns one replacement of a range of text, so the editor can apply it
//! as a single undo step. Nothing here ever adds escape characters.

use crate::markdown::{self, Kind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// Byte range to replace.
    pub start: usize,
    pub end: usize,
    pub insert: String,
    /// Selection after the edit, as byte offsets in the new text.
    pub select: (usize, usize),
}

/// The start of the line holding `pos` and the end of the line holding `end`.
fn line_span(text: &str, start: usize, end: usize) -> (usize, usize) {
    let ls = text[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    // A selection that ends at the very start of a line does not include that line.
    let end = if end > start && text[..end].ends_with('\n') {
        end - 1
    } else {
        end
    };
    let le = text[end..]
        .find('\n')
        .map(|i| end + i)
        .unwrap_or(text.len());
    (ls, le)
}

/// The block prefix of a line: heading marks, quote marks, list and task markers,
/// with the spaces after them.
fn block_prefix_len(line: &str) -> usize {
    let mut pos = 0;
    loop {
        let rest = &line[pos..];
        let sp = rest.len() - rest.trim_start_matches(' ').len();
        let body = &rest[sp..];
        if body.starts_with('>') {
            pos += sp + 1;
            if line[pos..].starts_with(' ') {
                pos += 1;
            }
            continue;
        }
        if body.starts_with('#') {
            let n = body.bytes().take_while(|b| *b == b'#').count();
            let after = &body[n..];
            if n <= 6 && (after.is_empty() || after.starts_with(' ')) {
                pos += sp + n;
                pos += line[pos..].len() - line[pos..].trim_start_matches(' ').len();
                return pos;
            }
        }
        let m = markdown::list_marker_len(body);
        if m > 0 {
            pos += sp + m;
            pos += line[pos..].len() - line[pos..].trim_start_matches(' ').len();
            let r = &line[pos..];
            if r.starts_with("[ ]") || r.starts_with("[x]") || r.starts_with("[X]") {
                pos += 3;
                pos += line[pos..].len() - line[pos..].trim_start_matches(' ').len();
            }
            return pos;
        }
        return pos;
    }
}

fn map_lines(text: &str, sel: (usize, usize), f: impl Fn(&str, usize) -> String) -> Edit {
    let (ls, le) = line_span(text, sel.0.min(sel.1), sel.0.max(sel.1));
    let lines: Vec<&str> = text[ls..le].split('\n').collect();
    let new: Vec<String> = lines.iter().enumerate().map(|(i, l)| f(l, i)).collect();
    let insert = new.join("\n");
    let caret = ls + insert.len();
    let select = if sel.0 == sel.1 && lines.len() == 1 {
        (caret, caret)
    } else {
        (ls, caret)
    };
    Edit {
        start: ls,
        end: le,
        insert,
        select,
    }
}

/// Applies a style (README 7.3) to the paragraph holding the cursor or to every line in
/// the selection. The style's Markdown replaces any heading, quote or list mark already
/// there; an empty style (Body) leaves the plain text. `"```"` wraps the lines in a code
/// block instead.
pub fn apply_style(text: &str, sel: (usize, usize), markdown: &str) -> Edit {
    let markdown = markdown.trim();
    if markdown.starts_with("```") || markdown.starts_with("~~~") {
        let (ls, le) = line_span(text, sel.0.min(sel.1), sel.0.max(sel.1));
        let inner = &text[ls..le];
        let insert = format!("{markdown}\n{inner}\n{}", &markdown[..3]);
        let caret = ls + markdown.len() + 1 + inner.len();
        return Edit {
            start: ls,
            end: le,
            insert,
            select: (caret, caret),
        };
    }
    let numbered = markdown
        .trim_end_matches(['.', ')'])
        .chars()
        .all(|c| c.is_ascii_digit())
        && !markdown.is_empty()
        && markdown.ends_with(['.', ')']);
    map_lines(text, sel, |line, i| {
        if line.trim().is_empty() && !(sel.0 == sel.1) {
            return line.to_string();
        }
        let indent = if markdown.starts_with('-')
            || markdown.starts_with('*')
            || markdown.starts_with('+')
            || numbered
        {
            // Lists keep their nesting.
            &line[..line.len() - line.trim_start_matches(' ').len()]
        } else {
            ""
        };
        let rest = &line[block_prefix_len(line)..];
        if markdown.is_empty() {
            rest.to_string()
        } else if numbered {
            let sep = markdown.chars().last().unwrap();
            format!("{indent}{}{sep} {rest}", i + 1)
        } else {
            format!("{indent}{markdown} {rest}")
        }
    })
}

/// Toggles a list: if every selected line already has this kind of list mark, the marks are
/// removed; otherwise the lines become list items.
pub fn toggle_list(text: &str, sel: (usize, usize), numbered: bool) -> Edit {
    let (ls, le) = line_span(text, sel.0.min(sel.1), sel.0.max(sel.1));
    let all_listed = text[ls..le]
        .split('\n')
        .filter(|l| !l.trim().is_empty())
        .all(|l| {
            let b = l.trim_start();
            let m = markdown::list_marker_len(b);
            m > 0 && (b.as_bytes()[0].is_ascii_digit() == numbered)
        });
    if all_listed {
        map_lines(text, sel, |line, _| {
            line[block_prefix_len(line)..].to_string()
        })
    } else {
        apply_style(text, sel, if numbered { "1." } else { "-" })
    }
}

/// Bold (`**`) or italic (`*`): wraps the selection, or unwraps it if it is already
/// wrapped. With no selection, puts the marks around the cursor.
pub fn toggle_wrap(text: &str, sel: (usize, usize), mark: &str) -> Edit {
    let (s, e) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let n = mark.len();
    let inner = &text[s..e];
    // Marks inside the selection.
    if inner.len() >= 2 * n
        && inner.starts_with(mark)
        && inner.ends_with(mark)
        && !is_longer_run(inner.as_bytes(), mark)
    {
        let stripped = inner[n..inner.len() - n].to_string();
        let len = stripped.len();
        return Edit {
            start: s,
            end: e,
            insert: stripped,
            select: (s, s + len),
        };
    }
    // Marks just outside it. Compared as bytes, because a few bytes back from the selection
    // can be the middle of a character: 한 takes three.
    let bytes = text.as_bytes();
    if bytes[..s].ends_with(mark.as_bytes())
        && bytes[e..].starts_with(mark.as_bytes())
        && !is_longer_run(
            &bytes[s.saturating_sub(n + 1)..(e + n + 1).min(bytes.len())],
            mark,
        )
    {
        return Edit {
            start: s - n,
            end: e + n,
            insert: inner.to_string(),
            select: (s - n, e - n),
        };
    }
    // Keep spaces at the edges of the selection outside the marks.
    let lead = inner.len() - inner.trim_start().len();
    let trail = inner.len() - inner.trim_end().len();
    let core = inner.trim();
    let insert = format!(
        "{}{mark}{core}{mark}{}",
        &inner[..lead],
        &inner[inner.len() - trail..]
    );
    let sel_start = s + lead + n;
    Edit {
        start: s,
        end: e,
        insert,
        select: (sel_start, sel_start + core.len()),
    }
}

/// `*` inside `**bold**` must not be read as italic marks.
fn is_longer_run(s: &[u8], mark: &str) -> bool {
    let ch = mark.as_bytes()[0];
    let lead = s.iter().take_while(|b| **b == ch).count();
    let trail = s.iter().rev().take_while(|b| **b == ch).count();
    lead > mark.len() && lead != 3 || trail > mark.len() && trail != 3
}

/// Inserts a link around the selection: `[selection](url)`, with the address selected so
/// it can be typed over.
pub fn insert_link(text: &str, sel: (usize, usize), url: &str) -> Edit {
    let (s, e) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let label = &text[s..e];
    let label = if label.is_empty() { "link" } else { label };
    let insert = format!("[{label}]({url})");
    let url_start = s + 1 + label.len() + 2;
    Edit {
        start: s,
        end: e,
        insert,
        select: (url_start, url_start + url.len()),
    }
}

/// Clear formatting: removes every Markdown mark from the selected lines (or the current
/// line), leaving the readable text and never adding escape characters. Links keep their
/// text and lose their address.
pub fn clear_formatting(text: &str, sel: (usize, usize)) -> Edit {
    let (ls, le) = if sel.0 == sel.1 {
        line_span(text, sel.0, sel.1)
    } else {
        (sel.0.min(sel.1), sel.0.max(sel.1))
    };
    let (ls, le) = line_span(text, ls, le);
    let region = &text[ls..le];
    let doc = markdown::parse(region);
    let mut cut: Vec<(usize, usize)> = doc
        .spans
        .iter()
        .filter(|s| matches!(s.kind, Kind::Mark | Kind::ListMarker | Kind::TaskBox { .. }))
        .map(|s| (s.start, s.end))
        .collect();
    // A list marker's following space goes too.
    for s in doc
        .spans
        .iter()
        .filter(|s| matches!(s.kind, Kind::ListMarker | Kind::TaskBox { .. }))
    {
        if region[s.end..].starts_with(' ') {
            cut.push((s.end, s.end + 1));
        }
    }
    cut.sort();
    let mut out = String::new();
    let mut pos = 0;
    for (s, e) in cut {
        if s > pos {
            out.push_str(&region[pos..s]);
        }
        pos = pos.max(e);
    }
    out.push_str(&region[pos.min(region.len())..]);
    let len = out.len();
    Edit {
        start: ls,
        end: le,
        insert: out,
        select: (ls, ls + len),
    }
}

/// Applies an edit to a string (used by tests and by the app's own model of the text).
pub fn apply(text: &str, e: &Edit) -> String {
    format!("{}{}{}", &text[..e.start], e.insert, &text[e.end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, sel: (usize, usize), f: impl Fn(&str, (usize, usize)) -> Edit) -> String {
        apply(text, &f(text, sel))
    }

    #[test]
    fn bold_and_italic_next_to_hangul() {
        // The bytes just before the selection are the middle of a syllable.
        let t = "한글 메모";
        let e = toggle_wrap(t, (7, 13), "**");
        assert_eq!(apply(t, &e), "한글 **메모**");
        let e = toggle_wrap(t, (6, 6), "*");
        assert_eq!(apply(t, &e), "한글** 메모");
        let t = "한**글**자";
        let e = toggle_wrap(t, (5, 8), "**");
        assert_eq!(apply(t, &e), "한글자");
    }

    #[test]
    fn styles() {
        assert_eq!(
            run("hello\nworld", (1, 1), |t, s| apply_style(t, s, "#")),
            "# hello\nworld"
        );
        assert_eq!(
            run("## hello", (4, 4), |t, s| apply_style(t, s, "###")),
            "### hello"
        );
        assert_eq!(
            run("> hello", (3, 3), |t, s| apply_style(t, s, "")),
            "hello"
        );
        assert_eq!(
            run("# a\n> b\nc", (0, 9), |t, s| apply_style(t, s, ">")),
            "> a\n> b\n> c"
        );
        assert_eq!(
            run("a\nb", (0, 3), |t, s| apply_style(t, s, "1.")),
            "1. a\n2. b"
        );
        assert_eq!(
            run("- [ ] a", (0, 0), |t, s| apply_style(t, s, "##")),
            "## a"
        );
        assert_eq!(
            run("a\nb", (0, 3), |t, s| apply_style(t, s, "```")),
            "```\na\nb\n```"
        );
        // A selection ending at the start of a line does not touch that line.
        assert_eq!(run("a\nb", (0, 2), |t, s| apply_style(t, s, "#")), "# a\nb");
    }

    #[test]
    fn lists() {
        assert_eq!(
            run("a\nb", (0, 3), |t, s| toggle_list(t, s, false)),
            "- a\n- b"
        );
        assert_eq!(
            run("- a\n- b", (0, 7), |t, s| toggle_list(t, s, false)),
            "a\nb"
        );
        assert_eq!(
            run("  - a", (3, 3), |t, s| toggle_list(t, s, true)),
            "  1. a"
        );
    }

    #[test]
    fn wrap() {
        assert_eq!(
            run("a word here", (2, 6), |t, s| toggle_wrap(t, s, "**")),
            "a **word** here"
        );
        assert_eq!(
            run("a **word** here", (4, 8), |t, s| toggle_wrap(t, s, "**")),
            "a word here"
        );
        assert_eq!(
            run("a **word** here", (2, 10), |t, s| toggle_wrap(t, s, "**")),
            "a word here"
        );
        assert_eq!(
            run("a word ", (2, 7), |t, s| toggle_wrap(t, s, "*")),
            "a *word* "
        );
        assert_eq!(
            run("**bold**", (2, 6), |t, s| toggle_wrap(t, s, "*")),
            "***bold***"
        );
    }

    #[test]
    fn links_and_clear() {
        let e = insert_link("see this", (4, 8), "https://");
        assert_eq!(apply("see this", &e), "see [this](https://)");
        assert_eq!(&apply("see this", &e)[e.select.0..e.select.1], "https://");
        assert_eq!(
            run("# **Big** [x](u) \\*", (0, 0), clear_formatting),
            "Big x *"
        );
        assert_eq!(run("- [x] done\n> q", (0, 13), clear_formatting), "done\nq");
        // Never adds backslashes.
        assert!(!run("2 * 3 * 4", (0, 0), clear_formatting).contains('\\'));
    }
}
