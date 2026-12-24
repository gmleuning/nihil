//! Runs random mixtures of Hangul, emoji and Markdown through everything that slices text.
//! A panic closes nihil, so none of it may ever panic, whatever is typed or selected.

use nihil_core::{edit, find, markdown, session, utf16::OffsetMap};

const PIECES: &[&str] = &[
    "한", "글", "ㅎ", "😀", "é", "\u{3000}", "a", " ", "\t", "\n", "\n\n", "#", "# ", "*", "**",
    "_", "~~", "`", "```", "\\", "[", "]", "(", ")", "[^", "[[", "![", "<http://", ">",
    "https://", "|", "|-|", "- ", "1. ", "[ ] ", "!", "---",
];

#[test]
fn nothing_panics_on_any_text() {
    let mut seed: u64 = 88172645463325252;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % n
    };
    for _ in 0..10_000 {
        let pieces = next(14);
        let text: String = (0..pieces).map(|_| PIECES[next(PIECES.len())]).collect();

        let doc = markdown::parse(&text);
        for s in &doc.spans {
            assert!(text.get(s.start..s.end).is_some(), "{text:?}");
        }
        for h in &doc.headings {
            assert_eq!(h.line, text[..h.line_start].matches('\n').count(), "{text:?}");
        }
        markdown::readable_text(&text, &doc);
        session::name_words(&text, 1 + next(8));

        // Any selection the editor can report.
        let map = OffsetMap::new(&text);
        let units = map.len_utf16() + 1;
        let (a, b) = (map.to_byte(next(units)), map.to_byte(next(units)));
        let sel = (a.min(b), a.max(b));
        for e in [
            edit::toggle_wrap(&text, sel, "**"),
            edit::toggle_wrap(&text, sel, "*"),
            edit::toggle_list(&text, sel, false),
            edit::toggle_list(&text, sel, true),
            edit::insert_link(&text, sel, "https://"),
            edit::clear_formatting(&text, sel),
            edit::apply_style(&text, sel, "##"),
        ] {
            let new = edit::apply(&text, &e);
            assert!(new.get(e.select.0..e.select.1).is_some(), "{text:?}");
        }

        for (query, regex) in [("글", false), ("a", false), (".", true)] {
            let options = find::Options {
                match_case: false,
                whole_word: !regex,
                regex,
                escapes: true,
            };
            let s = find::Search::new(query, options).unwrap();
            s.next(&text, sel.1, true);
            s.previous(&text, sel.0, true);
            s.replace_all(&text, "한");
            for (at, _) in s.find_all(&text) {
                find::line_text(&text, at);
                find::line_of(&text, at);
            }
        }
    }
}
