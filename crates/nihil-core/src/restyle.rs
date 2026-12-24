//! Works out which parts of a note need new styling, so that a pause in typing restyles the
//! lines that changed and not the whole note.
//!
//! A note's styling is a list of cells: one style number for each UTF-16 unit, and one more
//! for the end of the text, which is where an empty last line keeps its paragraph style.

/// A cell whose style on screen is not known, so it is always styled again.
pub const UNKNOWN: u16 = u16::MAX;

/// Part of a note that needs `style`, in UTF-16 units. `end` can be one past the text's length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub style: u16,
}

/// Follows one edit from `old` to `new`: cells after it move along, and every line it touched
/// becomes unknown. Whole lines, because joined and split lines take on each other's styles,
/// and because "aa" becoming "aaa" does not tell which "a" is the new one.
pub fn follow_edit(cells: &mut Vec<u16>, old: &str, new: &str) {
    if old == new {
        return;
    }
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let short = a.len().min(b.len());
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    // Where the same start and the same end overlap, the edit can be anywhere in the overlap.
    let (start, end) = (start.min(short - end), end.min(short - start));

    let line = a[..start]
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(0, |i| i + 1);
    let head = units(&new[..line]);
    // Known again after the first line break that follows the edit.
    let rest = b.len() - end;
    let kept = match b[rest..].iter().position(|&c| c == b'\n') {
        Some(i) => units(&new[rest + i + 1..]) + 1,
        None => 0,
    };
    let len = units(new) + 1;
    if head + kept > len || head + kept > cells.len() {
        *cells = vec![UNKNOWN; len];
        return;
    }
    let unknown = std::iter::repeat_n(UNKNOWN, len - head - kept);
    cells.splice(head..cells.len() - kept, unknown);
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The parts of `want` that differ from `have`.
pub fn differing(have: &[u16], want: &[u16]) -> Vec<Run> {
    debug_assert_eq!(have.len(), want.len());
    let mut runs: Vec<Run> = Vec::new();
    for (i, (h, &w)) in have.iter().zip(want).enumerate() {
        if *h == w {
            continue;
        }
        match runs.last_mut() {
            Some(r) if r.end == i && r.style == w => r.end = i + 1,
            _ => runs.push(Run {
                start: i,
                end: i + 1,
                style: w,
            }),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Styles each character by what its line looks like, as Markdown roughly does.
    fn cells(t: &str) -> Vec<u16> {
        let mut v = Vec::new();
        for line in t.split_inclusive('\n') {
            let style = line.bytes().next().unwrap() as u16;
            v.extend(line.encode_utf16().map(|_| style));
        }
        v.push(0);
        v
    }

    fn known_after(old: &str, new: &str) -> Vec<u16> {
        let mut c = cells(old);
        follow_edit(&mut c, old, new);
        assert_eq!(c.len(), new.encode_utf16().count() + 1, "{old:?} {new:?}");
        // Whatever is still known must be right.
        for (i, (h, w)) in c.iter().zip(cells(new)).enumerate() {
            assert!(*h == UNKNOWN || *h == w, "{old:?} {new:?} at {i}");
        }
        c
    }

    #[test]
    fn only_the_edited_line_becomes_unknown() {
        let c = known_after("aa\n글bb\ncc\n", "aa\n글xbb\ncc\n");
        let u = UNKNOWN;
        let (a, d) = (b'a' as u16, b'c' as u16);
        assert_eq!(c, [a, a, a, u, u, u, u, u, d, d, d, 0]);
    }

    #[test]
    fn a_repeated_letter_makes_its_line_unknown() {
        let c = known_after("x\naaaa\nz\n", "x\naaaaa\nz\n");
        assert!(c[2..8].iter().all(|&c| c == UNKNOWN));
        assert_eq!(c[0], b'x' as u16);
        assert_eq!(c[8], b'z' as u16);
    }

    #[test]
    fn any_edit_leaves_only_right_cells() {
        let parts = ["", "a", "\n", "\n\n", "한", "😀", "# b\n", "a\na", "글\n"];
        for a in parts {
            for b in parts {
                for c in parts {
                    for d in parts {
                        known_after(&format!("{a}{b}{d}"), &format!("{a}{c}{d}"));
                    }
                }
            }
        }
    }

    #[test]
    fn differences_are_joined_by_style() {
        let u = UNKNOWN;
        let r = differing(&[1, 2, 2, u, u, 5], &[1, 3, 3, 3, 4, 5]);
        let run = |start, end, style| Run { start, end, style };
        assert_eq!(r, [run(1, 4, 3), run(4, 5, 4)]);
        assert!(differing(&[1, 2], &[1, 2]).is_empty());
    }
}
