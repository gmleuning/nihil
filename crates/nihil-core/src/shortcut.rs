//! Keyboard shortcuts written as text in `settings.toml`, such as `"Ctrl+Shift+F"`.

use std::fmt;

/// A key combination. `key` is a Windows virtual-key code, so the app can match it
/// directly against keyboard messages; it is a plain number here so this crate stays
/// platform-independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: u16,
}

const NAMED: &[(&str, u16)] = &[
    ("backspace", 0x08),
    ("tab", 0x09),
    ("enter", 0x0D),
    ("return", 0x0D),
    ("escape", 0x1B),
    ("esc", 0x1B),
    ("space", 0x20),
    ("pageup", 0x21),
    ("pgup", 0x21),
    ("pagedown", 0x22),
    ("pgdn", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("insert", 0x2D),
    ("ins", 0x2D),
    ("delete", 0x2E),
    ("del", 0x2E),
    ("plus", 0xBB),
    ("=", 0xBB),
    ("minus", 0xBD),
    ("-", 0xBD),
    (",", 0xBC),
    ("comma", 0xBC),
    (".", 0xBE),
    ("period", 0xBE),
    ("/", 0xBF),
    (";", 0xBA),
    ("'", 0xDE),
    ("`", 0xC0),
    ("[", 0xDB),
    ("]", 0xDD),
    ("\\", 0xDC),
    ("numpadplus", 0x6B),
    ("numpadminus", 0x6D),
];

/// Display names used when writing a chord back out.
fn key_name(key: u16) -> String {
    match key {
        0x30..=0x39 | 0x41..=0x5A => (key as u8 as char).to_string(),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        0x60..=0x69 => format!("Numpad{}", key - 0x60),
        0xBB => "Plus".into(),
        0xBD => "Minus".into(),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x1B => "Escape".into(),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        _ => NAMED
            .iter()
            .find(|(_, k)| *k == key)
            .map(|(n, _)| n.to_string())
            .unwrap_or_else(|| format!("VK{key:#04X}")),
    }
}

impl Chord {
    /// Parses text like `Ctrl+Shift+F`, `F3`, `Ctrl+Plus` or `Ctrl+Alt+1`.
    pub fn parse(s: &str) -> Result<Chord, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty shortcut".into());
        }
        // Split on '+', but a trailing "++" means the plus key.
        let mut parts: Vec<String> = Vec::new();
        let mut rest = s;
        if let Some(stripped) = rest.strip_suffix("++") {
            rest = stripped;
            parts.extend(
                rest.split('+')
                    .filter(|p| !p.is_empty())
                    .map(|p| p.trim().to_string()),
            );
            parts.push("plus".into());
        } else {
            parts.extend(rest.split('+').map(|p| p.trim().to_string()));
        }
        let (key_part, mods) = parts.split_last().ok_or("empty shortcut")?;
        let mut c = Chord {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key: 0,
        };
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                "win" | "windows" => c.win = true,
                "" => return Err(format!("\"{s}\" has an empty part")),
                other => {
                    return Err(format!(
                        "\"{other}\" is not a modifier (use Ctrl, Alt, Shift or Win)"
                    ))
                }
            }
        }
        c.key = parse_key(key_part)
            .ok_or_else(|| format!("\"{key_part}\" is not a key nihil knows"))?;
        Ok(c)
    }
}

fn parse_key(k: &str) -> Option<u16> {
    let lower = k.to_ascii_lowercase();
    if k.len() == 1 {
        let ch = k.as_bytes()[0].to_ascii_uppercase();
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            return Some(ch as u16);
        }
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x6F + n);
        }
    }
    if let Some(n) = lower
        .strip_prefix("numpad")
        .and_then(|n| n.parse::<u16>().ok())
    {
        if n <= 9 {
            return Some(0x60 + n);
        }
    }
    NAMED.iter().find(|(n, _)| *n == lower).map(|(_, v)| *v)
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.ctrl {
            f.write_str("Ctrl+")?;
        }
        if self.alt {
            f.write_str("Alt+")?;
        }
        if self.shift {
            f.write_str("Shift+")?;
        }
        if self.win {
            f.write_str("Win+")?;
        }
        f.write_str(&key_name(self.key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        let c = Chord::parse("Ctrl+Shift+F").unwrap();
        assert!(c.ctrl && c.shift && !c.alt);
        assert_eq!(c.key, b'F' as u16);
        assert_eq!(
            Chord::parse("ctrl+plus").unwrap(),
            Chord::parse("Ctrl+=").unwrap()
        );
        assert_eq!(
            Chord::parse("Ctrl++").unwrap(),
            Chord::parse("Ctrl+Plus").unwrap()
        );
        assert_eq!(Chord::parse("F3").unwrap().key, 0x72);
        assert_eq!(
            Chord::parse("Ctrl+Alt+1").unwrap().to_string(),
            "Ctrl+Alt+1"
        );
        assert!(Chord::parse("Hyper+X").is_err());
        assert!(Chord::parse("Ctrl+Nope").is_err());
        assert!(Chord::parse("").is_err());
    }
}
