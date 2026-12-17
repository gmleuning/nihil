//! Find and replace (README section 8).
//!
//! Text is searched with `\n` line breaks whatever the file's style, so `\n` matches every
//! line break, and a line break put in by a replacement is written in the file's own style
//! when the file is saved.

use regex::{Regex, RegexBuilder};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// `\n`, `\t` and `\\` escapes in plain (non-regex) searches and replacements.
    pub escapes: bool,
}

/// Turns `\n`, `\t` and `\\` into a line break, a tab and a backslash. Any other
/// backslash is kept as typed.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('t') => {
                    chars.next();
                    out.push('\t');
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Line breaks typed into the find box (Shift+Enter, or pasted) come in as `\r\n`.
fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// A compiled search.
#[derive(Clone, Debug)]
pub struct Search {
    re: Regex,
    regex_mode: bool,
    escapes: bool,
}

impl Search {
    pub fn new(query: &str, opts: Options) -> Result<Search, String> {
        let query = normalize(query);
        if query.is_empty() {
            return Err("nothing to find".into());
        }
        let mut pattern = if opts.regex {
            query
        } else if opts.escapes {
            regex::escape(&unescape(&query))
        } else {
            regex::escape(&query)
        };
        if opts.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!opts.match_case)
            .multi_line(true)
            .crlf(false)
            .build()
            .map_err(|e| match e {
                regex::Error::Syntax(s) => {
                    s.lines().last().unwrap_or("bad pattern").trim().to_string()
                }
                other => other.to_string(),
            })?;
        Ok(Search {
            re,
            regex_mode: opts.regex,
            escapes: opts.escapes,
        })
    }

    /// Every match as a byte range.
    pub fn find_all(&self, text: &str) -> Vec<(usize, usize)> {
        self.re
            .find_iter(text)
            .map(|m| (m.start(), m.end()))
            .filter(|(s, e)| e > s)
            .collect()
    }

    /// The next match at or after `from`, wrapping to the start if `wrap` is set.
    pub fn next(&self, text: &str, from: usize, wrap: bool) -> Option<(usize, usize)> {
        let from = floor_boundary(text, from.min(text.len()));
        self.re
            .find_iter(&text[from..])
            .map(|m| (from + m.start(), from + m.end()))
            .find(|(s, e)| e > s)
            .or_else(|| {
                if wrap {
                    self.find_all(text).into_iter().next()
                } else {
                    None
                }
            })
    }

    /// The last match that ends at or before `before`, wrapping to the end if `wrap` is set.
    pub fn previous(&self, text: &str, before: usize, wrap: bool) -> Option<(usize, usize)> {
        let all = self.find_all(text);
        all.iter()
            .rev()
            .find(|(_, e)| *e <= before)
            .copied()
            .or_else(|| if wrap { all.last().copied() } else { None })
    }

    /// The replacement text for one match.
    pub fn replacement_for(&self, text: &str, range: (usize, usize), replacement: &str) -> String {
        let replacement = normalize(replacement);
        if self.regex_mode {
            let rep = regex_replacement(&replacement);
            match self.re.captures(&text[range.0..range.1]) {
                Some(caps) if caps.get(0).map(|m| m.start()) == Some(0) => {
                    let mut out = String::new();
                    caps.expand(&rep, &mut out);
                    out
                }
                _ => rep,
            }
        } else if self.escapes {
            unescape(&replacement)
        } else {
            replacement
        }
    }

    /// Replaces every match, returning the new text and the number of replacements.
    pub fn replace_all(&self, text: &str, replacement: &str) -> (String, usize) {
        let replacement = normalize(replacement);
        let n = self.find_all(text).len();
        let out = if self.regex_mode {
            self.re
                .replace_all(text, regex_replacement(&replacement).as_str())
                .into_owned()
        } else {
            let lit = if self.escapes {
                unescape(&replacement)
            } else {
                replacement
            };
            self.re
                .replace_all(text, regex::NoExpand(&lit))
                .into_owned()
        };
        (out, n)
    }
}

/// Regex replacements accept `$1`, `${name}` and also `\1`; `\n` and `\t` mean a line
/// break and a tab; a literal `$` is `$$`.
fn regex_replacement(rep: &str) -> String {
    let mut out = String::with_capacity(rep.len());
    let mut chars = rep.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some(d) if d.is_ascii_digit() => {
                    let mut num = String::new();
                    while let Some(d) = chars.peek().copied().filter(|d| d.is_ascii_digit()) {
                        num.push(d);
                        chars.next();
                    }
                    out.push_str(&format!("${{{num}}}"));
                }
                Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('t') => {
                    chars.next();
                    out.push('\t');
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn floor_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// The 1-based line number of a byte offset.
pub fn line_of(text: &str, pos: usize) -> usize {
    text[..floor_boundary(text, pos.min(text.len()))]
        .matches('\n')
        .count()
        + 1
}

/// The text of the line holding a byte offset, for listing find-in-all-tabs results.
pub fn line_text(text: &str, pos: usize) -> &str {
    let pos = floor_boundary(text, pos.min(text.len()));
    let start = text[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = text[pos..]
        .find('\n')
        .map(|i| pos + i)
        .unwrap_or(text.len());
    &text[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> Options {
        Options {
            escapes: true,
            ..Default::default()
        }
    }

    #[test]
    fn plain_search_with_line_breaks() {
        let s = Search::new(r"a\nb", opts()).unwrap();
        assert_eq!(s.find_all("a\nb a b"), vec![(0, 3)]);
        // Joining lines.
        let s = Search::new(r"\n", opts()).unwrap();
        assert_eq!(s.replace_all("one\ntwo\nthree", ", ").0, "one, two, three");
        // Splitting a list.
        let s = Search::new(", ", opts()).unwrap();
        assert_eq!(s.replace_all("a, b, c", r"\n").0, "a\nb\nc");
        // Tabs and literal backslashes.
        let s = Search::new(r"\t", opts()).unwrap();
        assert_eq!(s.replace_all("a\tb", r"\\").0, r"a\b");
    }

    #[test]
    fn shift_enter_line_break_in_query() {
        let s = Search::new("a\r\nb", opts()).unwrap();
        assert_eq!(s.find_all("a\nb"), vec![(0, 3)]);
    }

    #[test]
    fn escapes_can_be_off() {
        let s = Search::new(r"a\nb", Options::default()).unwrap();
        assert_eq!(s.find_all("a\\nb a\nb"), vec![(0, 4)]);
    }

    #[test]
    fn plain_search_does_not_expand_dollars() {
        let s = Search::new("x", opts()).unwrap();
        assert_eq!(s.replace_all("x", "$1").0, "$1");
    }

    #[test]
    fn case_and_whole_word() {
        let s = Search::new("cat", opts()).unwrap();
        assert_eq!(s.find_all("Cat concat").len(), 2);
        let s = Search::new(
            "cat",
            Options {
                match_case: true,
                whole_word: true,
                ..opts()
            },
        )
        .unwrap();
        assert_eq!(s.find_all("Cat cat concat"), vec![(4, 7)]);
    }

    #[test]
    fn regex_multiline_and_groups() {
        let o = Options {
            regex: true,
            ..opts()
        };
        let s = Search::new(r"(\w+)\n(\w+)", o).unwrap();
        assert_eq!(s.replace_all("ab\ncd", r"$2 \1").0, "cd ab");
        let s = Search::new(r"^- ", o).unwrap();
        assert_eq!(s.replace_all("- a\n- b", "* ").0, "* a\n* b");
        let s = Search::new(r"(\d+)", o).unwrap();
        assert_eq!(s.replacement_for("x 42", (2, 4), "[$1]"), "[42]");
        assert!(Search::new("(", o).is_err());
    }

    #[test]
    fn next_previous_wrap() {
        let s = Search::new("a", opts()).unwrap();
        let t = "a b a";
        assert_eq!(s.next(t, 1, false), Some((4, 5)));
        assert_eq!(s.next(t, 5, false), None);
        assert_eq!(s.next(t, 5, true), Some((0, 1)));
        assert_eq!(s.previous(t, 4, false), Some((0, 1)));
        assert_eq!(s.previous(t, 0, true), Some((4, 5)));
    }

    #[test]
    fn line_helpers() {
        assert_eq!(line_of("a\nb\nc", 4), 3);
        assert_eq!(line_text("a\nbcd\ne", 3), "bcd");
    }
}
