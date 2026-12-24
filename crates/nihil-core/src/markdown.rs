//! Reading Markdown for display (README section 7).
//!
//! The parser never changes text. It returns spans over the text saying how each part
//! should look in the formatted view, and which characters are Markdown marks that the
//! formatted view hides. The editor applies these as formatting on top of the exact file
//! text, so switching views cannot change a single character, by construction.
//!
//! Supported (README 7.2): headings, bold, italic, strikethrough, links, inline code and
//! fenced code blocks, block quotes, ordered and unordered lists with nesting, task-list
//! checkboxes, tables and horizontal rules. Left alone as plain text: footnotes, wiki links,
//! callouts, images, front matter and anything else.
//!
//! All offsets are byte offsets into the text, which uses `\n` line breaks.

/// What a span of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A Markdown mark, hidden in the formatted view and not counted in word counts.
    Mark,
    Heading(u8),
    Bold,
    Italic,
    Strike,
    Code,
    CodeBlock,
    Link,
    Quote,
    ListMarker,
    TaskBox {
        checked: bool,
    },
    Table,
    Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// A heading and the section it can fold (README 7.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    /// Number of the heading's line in the text, counting from 0.
    pub line: usize,
    /// Start of the heading line.
    pub line_start: usize,
    /// End of the heading line, before its `\n`.
    pub line_end: usize,
    /// End of the section: the start of the next heading of the same or a higher level,
    /// or the end of the text.
    pub section_end: usize,
}

impl Heading {
    /// The range a fold hides: every line after the heading line, up to the next heading
    /// of the same or a higher level. Empty when there is nothing under the heading.
    pub fn fold_range(&self) -> (usize, usize) {
        let start = (self.line_end + 1).min(self.section_end);
        (start, self.section_end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkTarget {
    /// The visible text of the link (or the whole address for a bare or angle-bracket link).
    pub start: usize,
    pub end: usize,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doc {
    /// Sorted by start. Spans may nest (bold inside a heading) but marks never overlap
    /// other marks.
    pub spans: Vec<Span>,
    pub headings: Vec<Heading>,
    pub links: Vec<LinkTarget>,
}

impl Doc {
    pub fn marks(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.spans
            .iter()
            .filter(|s| s.kind == Kind::Mark)
            .map(|s| (s.start, s.end))
    }

    /// The heading whose line contains `pos`.
    pub fn heading_at_line(&self, pos: usize) -> Option<&Heading> {
        self.headings
            .iter()
            .find(|h| h.line_start <= pos && pos <= h.line_end)
    }

    /// The innermost heading whose section contains `pos`.
    pub fn section_at(&self, pos: usize) -> Option<&Heading> {
        self.headings
            .iter()
            .filter(|h| h.line_start <= pos && pos < h.section_end.max(h.line_end + 1))
            .max_by_key(|h| h.level)
    }

    pub fn link_at(&self, pos: usize) -> Option<&LinkTarget> {
        self.links.iter().find(|l| l.start <= pos && pos < l.end)
    }
}

/// Where to draw the fold arrow of one heading. Unlike a [`Heading`] this stands on its
/// own: it is never used to index into the text, which may have been edited since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldMark {
    /// The heading's first character, in UTF-16 units.
    pub cp: usize,
    pub level: u8,
    pub folded: bool,
}

/// Keeps fold arrows beside their headings between an edit and the next parse. The edit
/// changed the text's length from `old_len` to `new_len` and left the cursor at `caret`
/// (all in UTF-16 units). Arrows of headings that were edited away are dropped.
pub fn shift_marks(marks: &mut Vec<FoldMark>, old_len: usize, new_len: usize, caret: usize) {
    // Everything after the cursor is unchanged, so it sat this far into the old text.
    let old_end = (caret + old_len).saturating_sub(new_len);
    marks.retain_mut(|m| {
        if m.cp >= old_end {
            m.cp = (m.cp + new_len).saturating_sub(old_len);
            true
        } else {
            m.cp < caret
        }
    });
}

/// The text a reader sees in the formatted view: the text with every mark removed.
/// Used for word and character counts (README section 4).
pub fn readable_text(text: &str, doc: &Doc) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    let mut marks: Vec<(usize, usize)> = doc.marks().collect();
    marks.sort();
    for (s, e) in marks {
        if s > pos {
            out.push_str(&text[pos..s]);
        }
        pos = pos.max(e);
    }
    if pos < text.len() {
        out.push_str(&text[pos..]);
    }
    out
}

/// Counts words: runs of text between spaces and line breaks (README section 4).
pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Counts characters, not counting line breaks.
pub fn count_chars(text: &str) -> usize {
    text.chars().filter(|c| *c != '\n' && *c != '\r').count()
}

struct Line {
    start: usize,
    end: usize,
}

fn lines(text: &str) -> Vec<Line> {
    let mut v = Vec::new();
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            v.push(Line { start, end: i });
            start = i + 1;
        }
    }
    v.push(Line {
        start,
        end: text.len(),
    });
    v
}

fn leading_spaces(s: &str) -> usize {
    s.bytes().take_while(|b| *b == b' ').count()
}

/// Parses the whole text.
pub fn parse(text: &str) -> Doc {
    let mut p = Parser {
        text,
        doc: Doc::default(),
    };
    p.blocks();
    p.doc
        .spans
        .sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    let n = p.doc.headings.len();
    for i in 0..n {
        let level = p.doc.headings[i].level;
        let end = p.doc.headings[i + 1..]
            .iter()
            .find(|h| h.level <= level)
            .map(|h| h.line_start)
            .unwrap_or(text.len());
        p.doc.headings[i].section_end = end;
    }
    p.doc
}

struct Parser<'a> {
    text: &'a str,
    doc: Doc,
}

impl<'a> Parser<'a> {
    fn span(&mut self, start: usize, end: usize, kind: Kind) {
        if end > start {
            self.doc.spans.push(Span { start, end, kind });
        }
    }

    fn blocks(&mut self) {
        let text = self.text;
        let ls = lines(text);
        let mut i = 0;

        // Front matter at the very start is left alone (README 7.2).
        if text.starts_with("---\n") || text == "---" {
            if let Some(close) = ls.iter().skip(1).position(|l| {
                let s = &text[l.start..l.end];
                s.trim_end() == "---" || s.trim_end() == "..."
            }) {
                i = close + 2;
            }
        }

        let mut fence: Option<(u8, usize)> = None;
        let mut callout = false;
        let mut in_table = false;
        while i < ls.len() {
            let Line { start, end } = ls[i];
            let line = &text[start..end];
            let indent = leading_spaces(line);
            let body = &line[indent..];

            if let Some((ch, len)) = fence {
                let run = body.bytes().take_while(|b| *b == ch).count();
                if indent <= 3 && run >= len && body[run..].trim().is_empty() {
                    self.span(start, end, Kind::Mark);
                    fence = None;
                } else {
                    self.span(start, end, Kind::CodeBlock);
                }
                i += 1;
                continue;
            }

            if line.trim().is_empty() {
                callout = false;
                in_table = false;
                i += 1;
                continue;
            }

            // Fenced code block.
            if indent <= 3 {
                if let Some(ch) = body.bytes().next().filter(|b| *b == b'`' || *b == b'~') {
                    let run = body.bytes().take_while(|b| *b == ch).count();
                    if run >= 3 && !(ch == b'`' && body[run..].contains('`')) {
                        self.span(start, end, Kind::Mark);
                        fence = Some((ch, run));
                        i += 1;
                        continue;
                    }
                }
            }

            // Heading.
            if indent <= 3 && body.starts_with('#') {
                let level = body.bytes().take_while(|b| *b == b'#').count();
                let after = &body[level..];
                if level <= 6
                    && (after.is_empty() || after.starts_with(' ') || after.starts_with('\t'))
                {
                    let content_start =
                        start + indent + level + (after.len() - after.trim_start().len());
                    // Optional closing sequence of #s, preceded by a space.
                    let trimmed_end = start + line.trim_end().len();
                    let mut content_end = trimmed_end;
                    // A heading with only spaces after its #s ("# ") ends before its content
                    // starts; read no tail then, or typing "# " would crash.
                    let tail = &text[content_start.min(trimmed_end)..trimmed_end];
                    let hashes = tail.bytes().rev().take_while(|b| *b == b'#').count();
                    if hashes > 0 {
                        let before = &tail[..tail.len() - hashes];
                        if before.is_empty() || before.ends_with(' ') {
                            content_end = content_start + before.trim_end().len();
                        }
                    }
                    let content_end = content_end.max(content_start);
                    self.span(start, content_start, Kind::Mark);
                    if content_end < end {
                        // Closing hashes and trailing spaces.
                        if content_end < trimmed_end {
                            self.span(content_end, trimmed_end, Kind::Mark);
                        }
                    }
                    self.span(start, end, Kind::Heading(level as u8));
                    self.doc.headings.push(Heading {
                        level: level as u8,
                        line: i,
                        line_start: start,
                        line_end: end,
                        section_end: end,
                    });
                    self.inline(content_start, content_end);
                    i += 1;
                    continue;
                }
            }

            // Horizontal rule.
            if indent <= 3 && is_rule(body) {
                self.span(start, end, Kind::Rule);
                i += 1;
                continue;
            }

            // Block quote.
            if indent <= 3 && body.starts_with('>') {
                let prev_is_quote = i > 0 && {
                    let p = &text[ls[i - 1].start..ls[i - 1].end];
                    p.trim_start().starts_with('>')
                };
                let mut pos = start + indent;
                let mut marks = Vec::new();
                loop {
                    let rest = &text[pos..end];
                    let sp = leading_spaces(rest);
                    if sp <= 3 && rest[sp..].starts_with('>') {
                        let mut m = pos + sp + 1;
                        if text[m..end].starts_with(' ') {
                            m += 1;
                        }
                        marks.push((pos, m));
                        pos = m;
                    } else {
                        break;
                    }
                }
                if !prev_is_quote {
                    callout = text[pos..end].trim_start().starts_with("[!");
                }
                if callout {
                    // Callouts are not supported: shown as plain text (README 7.2).
                    i += 1;
                    continue;
                }
                for (s, e) in marks {
                    self.span(s, e, Kind::Mark);
                }
                self.span(pos, end, Kind::Quote);
                self.list_or_inline(pos, end);
                i += 1;
                continue;
            }
            callout = false;

            // Table: a row with a pipe followed by a delimiter row, and the rows after it.
            if !in_table && line.contains('|') && i + 1 < ls.len() {
                let next = &text[ls[i + 1].start..ls[i + 1].end];
                if is_table_delimiter(next) {
                    in_table = true;
                }
            }
            if in_table {
                if line.contains('|') {
                    self.span(start, end, Kind::Table);
                    if !is_table_delimiter(line) {
                        self.table_cells(start, end);
                    }
                    i += 1;
                    continue;
                }
                in_table = false;
            }

            self.list_or_inline(start, end);
            i += 1;
        }
    }

    fn table_cells(&mut self, start: usize, end: usize) {
        let mut cell_start = start;
        let bytes = self.text.as_bytes();
        let mut k = start;
        while k < end {
            if bytes[k] == b'\\' {
                k += 2;
                continue;
            }
            if bytes[k] == b'|' {
                self.inline(cell_start, k);
                cell_start = k + 1;
            }
            k += 1;
        }
        self.inline(cell_start, end);
    }

    fn list_or_inline(&mut self, start: usize, end: usize) {
        let line = &self.text[start..end];
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let body = &line[indent..];
        let marker_len = list_marker_len(body);
        if marker_len > 0 {
            let m_start = start + indent;
            let m_end = m_start + marker_len;
            self.span(m_start, m_end, Kind::ListMarker);
            let mut content = m_end;
            let after = &self.text[m_end..end];
            let sp = after.len() - after.trim_start_matches(' ').len();
            let after_sp = &after[sp..];
            if after_sp.len() >= 3
                && (after_sp.starts_with("[ ]")
                    || after_sp.starts_with("[x]")
                    || after_sp.starts_with("[X]"))
                && (after_sp.len() == 3 || after_sp[3..].starts_with(' '))
            {
                let b = m_end + sp;
                self.span(
                    b,
                    b + 3,
                    Kind::TaskBox {
                        checked: !after_sp.starts_with("[ ]"),
                    },
                );
                content = b + 3;
            }
            self.inline(content, end);
        } else {
            self.inline(start, end);
        }
    }

    /// Inline syntax within one line.
    fn inline(&mut self, start: usize, end: usize) {
        let text = self.text;
        let bytes = text.as_bytes();
        let mut i = start;
        while i < end {
            let b = bytes[i];
            match b {
                b'\\' if i + 1 < end && bytes[i + 1].is_ascii_punctuation() => {
                    self.span(i, i + 1, Kind::Mark);
                    i += 2;
                }
                b'`' => {
                    let run = run_len(bytes, i, end, b'`');
                    if let Some(close) = find_run(bytes, i + run, end, b'`', run) {
                        self.span(i, i + run, Kind::Mark);
                        self.span(i + run, close, Kind::Code);
                        self.span(close, close + run, Kind::Mark);
                        i = close + run;
                    } else {
                        i += run;
                    }
                }
                b'!' if i + 1 < end && bytes[i + 1] == b'[' => {
                    // Images are not supported: skip the whole image so its text is not
                    // read as a link.
                    i = match self.link_parts(i + 1, end) {
                        Some((_, _, close)) => close,
                        None => i + 2,
                    };
                }
                b'[' if i + 1 < end && bytes[i + 1] == b'[' => {
                    // Wiki link: left alone.
                    i = match text[i + 2..end].find("]]") {
                        Some(k) => i + 2 + k + 2,
                        None => i + 2,
                    };
                }
                b'[' if i + 1 < end && bytes[i + 1] == b'^' => {
                    // Footnote reference: left alone.
                    i = match text[i..end].find(']') {
                        Some(k) => i + k + 1,
                        None => i + 2,
                    };
                }
                b'[' => {
                    if let Some((text_end, url, close)) = self.link_parts(i, end) {
                        self.span(i, i + 1, Kind::Mark);
                        self.span(i + 1, text_end, Kind::Link);
                        self.span(text_end, close, Kind::Mark);
                        self.doc.links.push(LinkTarget {
                            start: i + 1,
                            end: text_end,
                            url,
                        });
                        self.inline(i + 1, text_end);
                        i = close;
                    } else {
                        i += 1;
                    }
                }
                b'<' => {
                    let rest = &text[i + 1..end];
                    let is_auto = (rest.starts_with("http://")
                        || rest.starts_with("https://")
                        || rest.starts_with("mailto:"))
                        && rest.find('>').is_some_and(|k| !rest[..k].contains(' '));
                    if is_auto {
                        let k = rest.find('>').unwrap();
                        self.span(i, i + 1, Kind::Mark);
                        self.span(i + 1, i + 1 + k, Kind::Link);
                        self.span(i + 1 + k, i + 2 + k, Kind::Mark);
                        self.doc.links.push(LinkTarget {
                            start: i + 1,
                            end: i + 1 + k,
                            url: rest[..k].to_string(),
                        });
                        i += k + 2;
                    } else {
                        i += 1;
                    }
                }
                b'h' if (text[i..end].starts_with("http://")
                    || text[i..end].starts_with("https://"))
                    && (i == start || !is_word_byte(bytes[i - 1])) =>
                {
                    let len = text[i..end].find(char::is_whitespace).unwrap_or(end - i);
                    let url = text[i..i + len]
                        .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '\'', '"']);
                    let e = i + url.len();
                    self.span(i, e, Kind::Link);
                    self.doc.links.push(LinkTarget {
                        start: i,
                        end: e,
                        url: url.to_string(),
                    });
                    i = e.max(i + 1);
                }
                b'*' | b'_' | b'~' => {
                    let run = run_len(bytes, i, end, b);
                    if let Some(next) = self.emphasis(i, run, end, b) {
                        i = next;
                    } else {
                        i += run;
                    }
                }
                _ => {
                    // Step one whole character.
                    i += utf8_len(b);
                }
            }
        }
    }

    /// `[text](url)` starting at `open` (the `[`). Returns the end of the text, the url and
    /// the end of the whole link.
    fn link_parts(&self, open: usize, end: usize) -> Option<(usize, String, usize)> {
        let bytes = self.text.as_bytes();
        let mut depth = 0i32;
        let mut k = open;
        let mut text_end = None;
        while k < end {
            match bytes[k] {
                b'\\' => k += 1,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        text_end = Some(k);
                        break;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        let text_end = text_end?;
        if text_end + 1 >= end || bytes[text_end + 1] != b'(' {
            return None;
        }
        let mut depth = 0i32;
        let mut k = text_end + 1;
        while k < end {
            match bytes[k] {
                b'\\' => k += 1,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        let inner = self.text[text_end + 2..k].trim();
                        // Drop an optional title: [t](url "title").
                        let url = inner.split_whitespace().next().unwrap_or("");
                        let url = url.trim_start_matches('<').trim_end_matches('>');
                        return Some((text_end, url.to_string(), k + 1));
                    }
                }
                _ => {}
            }
            k += 1;
        }
        None
    }

    /// Emphasis opening at `i` with a run of `run` delimiter characters.
    fn emphasis(&mut self, i: usize, run: usize, end: usize, ch: u8) -> Option<usize> {
        let text = self.text;
        let bytes = text.as_bytes();
        let after = i + run;
        if after >= end || bytes[after].is_ascii_whitespace() {
            return None;
        }
        if ch == b'_' && i > 0 && is_word_byte(bytes[i - 1]) {
            return None;
        }
        let (kinds, want): (&[Kind], usize) = match (ch, run) {
            (b'~', 2) => (&[Kind::Strike], 2),
            (b'~', _) => return None,
            (_, 1) => (&[Kind::Italic], 1),
            (_, 2) => (&[Kind::Bold], 2),
            (_, 3) => (&[Kind::Bold, Kind::Italic], 3),
            _ => return None,
        };
        // Look for a closing run of the same length.
        let mut k = after;
        while k < end {
            let b = bytes[k];
            if b == b'\\' {
                k += 2;
                continue;
            }
            if b == b'`' {
                let r = run_len(bytes, k, end, b'`');
                k = find_run(bytes, k + r, end, b'`', r)
                    .map(|c| c + r)
                    .unwrap_or(k + r);
                continue;
            }
            if b == ch {
                let r = run_len(bytes, k, end, ch);
                let prev_ws = bytes[k - 1].is_ascii_whitespace();
                let next_word = k + r < end && is_word_byte(bytes[k + r]);
                if r == want && !prev_ws && !(ch == b'_' && next_word) {
                    self.span(i, after, Kind::Mark);
                    self.span(k, k + r, Kind::Mark);
                    for kind in kinds {
                        self.span(after, k, *kind);
                    }
                    self.inline(after, k);
                    return Some(k + r);
                }
                k += r;
                continue;
            }
            k += utf8_len(b);
        }
        None
    }
}

fn utf8_len(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b >= 0x80
}

fn run_len(bytes: &[u8], i: usize, end: usize, ch: u8) -> usize {
    bytes[i..end].iter().take_while(|b| **b == ch).count()
}

fn find_run(bytes: &[u8], from: usize, end: usize, ch: u8, len: usize) -> Option<usize> {
    let mut k = from;
    while k < end {
        if bytes[k] == ch {
            let r = run_len(bytes, k, end, ch);
            if r == len {
                return Some(k);
            }
            k += r;
        } else {
            k += 1;
        }
    }
    None
}

fn is_rule(body: &str) -> bool {
    let t = body.trim_end();
    let Some(ch) = t.chars().next() else {
        return false;
    };
    if !matches!(ch, '-' | '*' | '_') {
        return false;
    }
    t.chars().all(|c| c == ch || c == ' ' || c == '\t')
        && t.chars().filter(|c| *c == ch).count() >= 3
}

/// Length of a list marker at the start of `body` (`- `, `* `, `+ `, `1. `, `1) `),
/// not counting the space after it, or 0.
pub fn list_marker_len(body: &str) -> usize {
    let bytes = body.as_bytes();
    if bytes.is_empty() {
        return 0;
    }
    let followed_ok = |n: usize| bytes.len() == n || bytes[n] == b' ' || bytes[n] == b'\t';
    if matches!(bytes[0], b'-' | b'*' | b'+') && followed_ok(1) {
        return 1;
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && digits < bytes.len()
        && matches!(bytes[digits], b'.' | b')')
        && followed_ok(digits + 1)
    {
        return digits + 1;
    }
    0
}

fn is_table_delimiter(line: &str) -> bool {
    let t = line.trim();
    if !t.contains('|') && !t.contains('-') {
        return false;
    }
    let t = t.trim_start_matches('|').trim_end_matches('|');
    let cells: Vec<&str> = t.split('|').collect();
    line.contains('|')
        && !cells.is_empty()
        && cells.iter().all(|c| {
            let c = c.trim();
            let c = c.trim_start_matches(':').trim_end_matches(':');
            !c.is_empty() && c.bytes().all(|b| b == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(String, Kind)> {
        parse(text)
            .spans
            .iter()
            .map(|s| (text[s.start..s.end].to_string(), s.kind))
            .collect()
    }

    fn has(text: &str, piece: &str, kind: Kind) -> bool {
        kinds(text).iter().any(|(s, k)| s == piece && *k == kind)
    }

    fn readable(text: &str) -> String {
        readable_text(text, &parse(text))
    }

    #[test]
    fn heading_marks_with_only_spaces_after_them() {
        for t in ["#", "# ", "#\t", "##  ", "# \nnext", "text\n#  \n"] {
            let d = parse(t);
            assert_eq!(d.headings.len(), 1, "{t:?}");
            assert_eq!(readable_text(t, &d).trim(), t.replace('#', "").trim(), "{t:?}");
        }
    }

    #[test]
    fn heading_line_numbers() {
        let t = "intro\n# 제목\n본문\n\n```\n# code\n```\n## 둘째\n";
        let lines: Vec<usize> = parse(t).headings.iter().map(|h| h.line).collect();
        assert_eq!(lines, [1, 7]);
    }

    #[test]
    fn fold_marks_follow_edits() {
        let mark = |cp| FoldMark {
            cp,
            level: 1,
            folded: false,
        };
        let after = |cps: &[usize], old, new, caret| {
            let mut m: Vec<FoldMark> = cps.iter().map(|c| mark(*c)).collect();
            shift_marks(&mut m, old, new, caret);
            m.iter().map(|m| m.cp).collect::<Vec<_>>()
        };
        // One syllable typed at 6: only the heading below moves.
        assert_eq!(after(&[0, 10], 20, 21, 7), [0, 11]);
        // Typed right before a heading.
        assert_eq!(after(&[0, 10], 20, 21, 11), [0, 11]);
        // Backspace at 7.
        assert_eq!(after(&[0, 10], 20, 19, 6), [0, 9]);
        // Characters 3 to 12 deleted, with a heading in them.
        assert_eq!(after(&[0, 10, 15], 20, 11, 3), [0, 6]);
        // Everything deleted.
        assert_eq!(after(&[4, 10], 20, 0, 0), Vec::<usize>::new());
    }

    #[test]
    fn headings() {
        let t = "# Title\n\n## Sub ##\nbody";
        assert!(has(t, "# ", Kind::Mark));
        assert!(has(t, "# Title", Kind::Heading(1)));
        assert!(has(t, " ##", Kind::Mark));
        assert_eq!(readable(t), "Title\n\nSub\nbody");
        assert!(!has("#notaheading", "#", Kind::Mark));
        assert!(!has("####### seven", "####### ", Kind::Mark));
    }

    #[test]
    fn sections_for_folding() {
        let t = "# A\na\n## B\nb\n# C\nc";
        let d = parse(t);
        assert_eq!(d.headings.len(), 3);
        let a = &d.headings[0];
        assert_eq!(&t[a.fold_range().0..a.fold_range().1], "a\n## B\nb\n");
        let b = &d.headings[1];
        assert_eq!(&t[b.fold_range().0..b.fold_range().1], "b\n");
        let c = &d.headings[2];
        assert_eq!(&t[c.fold_range().0..c.fold_range().1], "c");
        let empty = parse("# only");
        let r = empty.headings[0].fold_range();
        assert_eq!(r.0, r.1);
    }

    #[test]
    fn emphasis() {
        assert!(has("a **b** c", "b", Kind::Bold));
        assert!(has("a *b* c", "b", Kind::Italic));
        assert!(has("a _b_ c", "b", Kind::Italic));
        assert!(has("***both***", "both", Kind::Bold));
        assert!(has("***both***", "both", Kind::Italic));
        assert!(has("~~gone~~", "gone", Kind::Strike));
        assert!(
            has("**bold *and italic***", "and italic", Kind::Italic)
                || has("**bold *and italic* x**", "and italic", Kind::Italic)
        );
        assert_eq!(readable("a **b** c"), "a b c");
        // Not emphasis.
        assert!(!has("snake_case_name", "case", Kind::Italic));
        assert!(!has("2 * 3 * 4", " 3 ", Kind::Italic));
        assert_eq!(readable("2 * 3 * 4"), "2 * 3 * 4");
    }

    #[test]
    fn code() {
        assert!(has("use `x*y*z` here", "x*y*z", Kind::Code));
        assert!(!has("use `x*y*z` here", "y", Kind::Italic));
        let t = "```rust\nlet *a* = 1;\n```\nafter";
        assert!(has(t, "let *a* = 1;", Kind::CodeBlock));
        assert!(!has(t, "a", Kind::Italic));
        assert!(has(t, "```rust", Kind::Mark));
        // A heading inside a code block is not a heading.
        assert!(parse("```\n# no\n```").headings.is_empty());
    }

    #[test]
    fn links() {
        let t = "see [the site](https://example.com \"t\") now";
        let d = parse(t);
        assert_eq!(d.links.len(), 1);
        assert_eq!(d.links[0].url, "https://example.com");
        assert_eq!(&t[d.links[0].start..d.links[0].end], "the site");
        assert_eq!(readable(t), "see the site now");
        let bare = parse("go to https://example.com/a. ok");
        assert_eq!(bare.links[0].url, "https://example.com/a");
        assert_eq!(parse("<https://x.org>").links[0].url, "https://x.org");
    }

    #[test]
    fn quotes_lists_tasks() {
        let t = "> quoted **b**\n> > nested";
        assert!(has(t, "> ", Kind::Mark));
        assert!(has(t, "quoted **b**", Kind::Quote));
        assert!(has(t, "b", Kind::Bold));
        assert_eq!(readable(t), "quoted b\nnested");
        let l = "- one\n  - two\n1. three\n- [x] done\n- [ ] todo";
        assert!(has(l, "-", Kind::ListMarker));
        assert!(has(l, "1.", Kind::ListMarker));
        assert!(has(l, "[x]", Kind::TaskBox { checked: true }));
        assert!(has(l, "[ ]", Kind::TaskBox { checked: false }));
        // List markers are visible text, not marks.
        assert_eq!(readable(l), l);
    }

    #[test]
    fn tables_and_rules() {
        let t = "| a | **b** |\n|---|:-:|\n| 1 | 2 |\n\nafter";
        assert!(has(t, "| a | **b** |", Kind::Table));
        assert!(has(t, "|---|:-:|", Kind::Table));
        assert!(has(t, "b", Kind::Bold));
        assert!(!has(t, "after", Kind::Table));
        assert!(has("---", "---", Kind::Rule));
        assert!(has("* * *", "* * *", Kind::Rule));
        assert!(!has("- item", "- item", Kind::Rule));
    }

    #[test]
    fn unsupported_syntax_is_plain() {
        for t in [
            "a footnote[^1] here",
            "[^1]: the note",
            "a [[wiki link]] here",
            "an image ![alt *x*](pic.png)",
            "---\ntitle: *x*\n# not heading\n---\nbody",
        ] {
            assert_eq!(readable(t), t, "{t}");
            assert!(parse(t).headings.is_empty(), "{t}");
        }
        let callout = "> [!note] Title\n> body **b**\n\n> real quote";
        assert!(!has(callout, "b", Kind::Bold));
        assert!(has(callout, "real quote", Kind::Quote));
    }

    #[test]
    fn escapes_hide_backslash_only() {
        assert_eq!(readable(r"not \*italic\*"), "not *italic*");
        assert!(!has(r"not \*italic\*", "italic", Kind::Italic));
    }

    #[test]
    fn counts() {
        assert_eq!(count_words(&readable("# Hello **world**\n- a b")), 5);
        assert_eq!(count_words("안녕하세요 세계"), 2);
        assert_eq!(count_chars("ab\ncd"), 4);
    }

    #[test]
    fn no_panic_on_odd_input() {
        for t in [
            "", "#", "*", "**", "`", "[", "[a](", "~~", "\n\n", "| |\n|-|", "> ", "1.", "- [",
            "é*é*", "**é**", "\\",
        ] {
            let d = parse(t);
            for s in &d.spans {
                assert!(s.start <= s.end && s.end <= t.len());
                assert!(
                    t.is_char_boundary(s.start) && t.is_char_boundary(s.end),
                    "{t:?}"
                );
            }
        }
    }
}
