//! Converting between byte offsets in Rust strings and UTF-16 offsets, which is how
//! RichEdit counts characters.

/// Offsets map for one text. Only non-ASCII characters take memory, so mostly-ASCII
/// text costs almost nothing.
#[derive(Clone, Debug, Default)]
pub struct OffsetMap {
    /// For each non-ASCII character: its start byte, the byte offset just after it, the
    /// UTF-16 offset just after it, and (bytes - utf16 units) up to that point.
    points: Vec<(usize, usize, usize, usize)>,
    len_bytes: usize,
    len_utf16: usize,
}

impl OffsetMap {
    pub fn new(text: &str) -> OffsetMap {
        let mut points = Vec::new();
        let mut delta = 0usize;
        let mut u = 0usize;
        for (b, c) in text.char_indices() {
            let n8 = c.len_utf8();
            let n16 = c.len_utf16();
            u += n16;
            if n8 != 1 {
                delta += n8 - n16;
                points.push((b, b + n8, u, delta));
            }
        }
        OffsetMap {
            points,
            len_bytes: text.len(),
            len_utf16: u,
        }
    }

    pub fn len_utf16(&self) -> usize {
        self.len_utf16
    }

    /// Byte offset (on a character boundary) to UTF-16 offset.
    pub fn to_utf16(&self, byte: usize) -> usize {
        let byte = byte.min(self.len_bytes);
        let i = self.points.partition_point(|p| p.1 <= byte);
        let delta = if i == 0 { 0 } else { self.points[i - 1].3 };
        byte - delta
    }

    /// UTF-16 offset to byte offset. An offset inside a surrogate pair moves to the start
    /// of the character.
    pub fn to_byte(&self, u16pos: usize) -> usize {
        let u16pos = u16pos.min(self.len_utf16);
        let i = self.points.partition_point(|p| p.2 <= u16pos);
        let delta = if i == 0 { 0 } else { self.points[i - 1].3 };
        let b = u16pos + delta;
        if let Some(next) = self.points.get(i) {
            if b > next.0 {
                return next.0;
            }
        }
        b.min(self.len_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let t = "aé한😀b\nx";
        let m = OffsetMap::new(t);
        assert_eq!(m.len_utf16(), t.encode_utf16().count());
        for (b, _) in t.char_indices().chain([(t.len(), ' ')]) {
            let u = m.to_utf16(b);
            assert_eq!(u, t[..b].encode_utf16().count(), "byte {b}");
            assert_eq!(m.to_byte(u), b, "u16 {u}");
        }
    }

    #[test]
    fn ascii_is_identity() {
        let m = OffsetMap::new("hello");
        assert_eq!(m.to_utf16(3), 3);
        assert_eq!(m.to_byte(3), 3);
    }
}
