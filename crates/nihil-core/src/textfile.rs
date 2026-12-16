//! Reading and writing text files without changing what is in them (README section 6).
//!
//! Text inside nihil always uses `\n` for line breaks. The encoding, byte order mark and
//! line-ending style found in the file are kept beside the text and used again on save,
//! so a file that is opened and saved without edits comes back byte for byte.

use std::fmt;

/// The encodings nihil reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    pub fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 with BOM",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
        }
    }

    /// Parses the names used in `settings.toml`.
    pub fn from_setting(s: &str) -> Option<Encoding> {
        match s.to_ascii_lowercase().replace(['_', ' '], "-").as_str() {
            "utf-8" | "utf8" => Some(Encoding::Utf8),
            "utf-8-bom" | "utf8-bom" => Some(Encoding::Utf8Bom),
            "utf-16-le" | "utf-16le" | "utf16le" => Some(Encoding::Utf16Le),
            "utf-16-be" | "utf-16be" | "utf16be" => Some(Encoding::Utf16Be),
            _ => None,
        }
    }

    pub const ALL: [Encoding; 4] = [
        Encoding::Utf8,
        Encoding::Utf8Bom,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
    ];
}

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Line-ending styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    /// Windows: carriage return plus line feed.
    Crlf,
    /// Unix: line feed.
    Lf,
    /// Classic Mac: carriage return alone.
    Cr,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Crlf => "Windows (CRLF)",
            LineEnding::Lf => "Unix (LF)",
            LineEnding::Cr => "Macintosh (CR)",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Crlf => "\r\n",
            LineEnding::Lf => "\n",
            LineEnding::Cr => "\r",
        }
    }

    pub fn from_setting(s: &str) -> Option<LineEnding> {
        match s.to_ascii_lowercase().as_str() {
            "crlf" | "windows" => Some(LineEnding::Crlf),
            "lf" | "unix" => Some(LineEnding::Lf),
            "cr" | "mac" => Some(LineEnding::Cr),
            _ => None,
        }
    }

    pub const ALL: [LineEnding; 3] = [LineEnding::Crlf, LineEnding::Lf, LineEnding::Cr];
}

/// A file's text plus everything needed to write it back unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    /// The text with every line break as `\n`.
    pub text: String,
    pub encoding: Encoding,
    /// The line-ending style to write back. When the file had no line breaks this is `None`
    /// and the caller picks the default for new notes.
    pub line_ending: Option<LineEnding>,
    /// The file used more than one line-ending style. nihil can only write one style back,
    /// so the caller must tell the person (see the README review notes).
    pub mixed_line_endings: bool,
    /// The bytes were not valid in any encoding nihil detects. They were read as UTF-8 and
    /// invalid sequences became U+FFFD; the caller must say so (README section 6).
    pub undetected_encoding: bool,
}

/// Decodes file bytes, detecting the encoding from the byte order mark or UTF-8 validity.
pub fn decode(bytes: &[u8]) -> Decoded {
    let (raw, encoding, undetected) = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let (s, bad) = utf8_lossy(rest);
        (s, Encoding::Utf8Bom, bad)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (utf16(rest, true), Encoding::Utf16Le, rest.len() % 2 != 0)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (utf16(rest, false), Encoding::Utf16Be, rest.len() % 2 != 0)
    } else {
        let (s, bad) = utf8_lossy(bytes);
        (s, Encoding::Utf8, bad)
    };
    let (text, line_ending, mixed) = normalize_line_endings(&raw);
    Decoded {
        text,
        encoding,
        line_ending,
        mixed_line_endings: mixed,
        undetected_encoding: undetected,
    }
}

/// Encodes text that uses `\n` line breaks into file bytes.
pub fn encode(text: &str, encoding: Encoding, line_ending: LineEnding) -> Vec<u8> {
    let with_eol: std::borrow::Cow<str> = if line_ending == LineEnding::Lf {
        std::borrow::Cow::Borrowed(text)
    } else {
        std::borrow::Cow::Owned(text.replace('\n', line_ending.as_str()))
    };
    match encoding {
        Encoding::Utf8 => with_eol.as_bytes().to_vec(),
        Encoding::Utf8Bom => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(with_eol.as_bytes());
            v
        }
        Encoding::Utf16Le => {
            let mut v = vec![0xFF, 0xFE];
            for u in with_eol.encode_utf16() {
                v.extend_from_slice(&u.to_le_bytes());
            }
            v
        }
        Encoding::Utf16Be => {
            let mut v = vec![0xFE, 0xFF];
            for u in with_eol.encode_utf16() {
                v.extend_from_slice(&u.to_be_bytes());
            }
            v
        }
    }
}

fn utf8_lossy(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_owned(), false),
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), true),
    }
}

fn utf16(bytes: &[u8], le: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if le {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Turns every CRLF, CR and LF into `\n` and reports which style was most common.
pub fn normalize_line_endings(s: &str) -> (String, Option<LineEnding>, bool) {
    let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                    crlf += 1;
                } else {
                    cr += 1;
                }
                out.push('\n');
            }
            '\n' => {
                lf += 1;
                out.push('\n');
            }
            _ => out.push(c),
        }
    }
    let kinds = [
        (crlf, LineEnding::Crlf),
        (lf, LineEnding::Lf),
        (cr, LineEnding::Cr),
    ];
    let used = kinds.iter().filter(|(n, _)| *n > 0).count();
    let dominant = kinds
        .iter()
        .filter(|(n, _)| *n > 0)
        // max_by_key returns the last maximum; iterate in reverse so CRLF wins ties.
        .rev()
        .max_by_key(|(n, _)| *n)
        .map(|(_, e)| *e);
    (out, dominant, used > 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(bytes: &[u8]) {
        let d = decode(bytes);
        let eol = d.line_ending.unwrap_or(LineEnding::Crlf);
        assert_eq!(
            encode(&d.text, d.encoding, eol),
            bytes,
            "round trip of {bytes:?}"
        );
    }

    #[test]
    fn round_trips_every_supported_form() {
        round_trip(b"");
        round_trip(b"one line");
        round_trip(b"a\r\nb\r\n");
        round_trip(b"a\nb\n");
        round_trip(b"a\rb\r");
        round_trip("\u{feff}h\u{e9}llo\r\n\u{d55c}\u{ad6d}어".as_bytes());
        round_trip(&[0xEF, 0xBB, 0xBF, b'x', b'\n']);
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("hi\r\nthere".encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        round_trip(&le);
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("hi\nthere".encode_utf16().flat_map(|u| u.to_be_bytes()))
            .collect();
        round_trip(&be);
    }

    #[test]
    fn detects_styles() {
        let d = decode(b"a\r\nb\nc\r\n");
        assert_eq!(d.text, "a\nb\nc\n");
        assert_eq!(d.line_ending, Some(LineEnding::Crlf));
        assert!(d.mixed_line_endings);
        assert_eq!(decode(b"x").line_ending, None);
        assert_eq!(decode(b"a\nb").line_ending, Some(LineEnding::Lf));
    }

    #[test]
    fn invalid_utf8_is_flagged_not_hidden() {
        let d = decode(&[b'a', 0xE9, b'b']);
        assert!(d.undetected_encoding);
        assert_eq!(d.encoding, Encoding::Utf8);
        assert_eq!(d.text, "a\u{fffd}b");
    }
}
