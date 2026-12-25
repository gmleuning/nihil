//! Showing Markdown in the formatted view (README section 7).
//!
//! The RichEdit control always holds exactly the file's text. The formatted view is only
//! character formatting on top of it: sizes, weights and colours for headings, emphasis,
//! code and links, and RichEdit's hidden-text attribute for the Markdown marks and for
//! folded sections. Nothing is inserted, removed or escaped, so switching views or saving
//! can never change a character.

use crate::richedit::*;
use crate::win::rgb;
use nihil_core::markdown::{Doc, Kind};
use nihil_core::restyle::{self, Run};
use nihil_core::settings::{parse_color, Colors, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Markdown shown formatted, marks hidden.
    Formatted,
    /// Markdown file shown as its raw characters.
    Syntax,
    /// Not a Markdown file: plain text.
    Plain,
}

impl View {
    pub fn as_str(self) -> &'static str {
        match self {
            View::Formatted => "formatted",
            View::Syntax => "syntax",
            View::Plain => "plain",
        }
    }

    pub fn parse(s: &str) -> Option<View> {
        match s {
            "formatted" => Some(View::Formatted),
            "syntax" => Some(View::Syntax),
            "plain" => Some(View::Plain),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            View::Formatted => "Formatted",
            View::Syntax => "Syntax",
            View::Plain => "Plain text",
        }
    }
}

/// Colours as COLORREFs.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub background: u32,
    pub text: u32,
    pub heading: u32,
    pub link: u32,
    pub quote: u32,
    pub code: u32,
    pub code_background: u32,
    pub list_marker: u32,
    pub rule: u32,
    pub table: u32,
    pub mark: u32,
}

impl Palette {
    pub fn from(c: &Colors) -> Palette {
        let p = |s: &str| rgb(parse_color(s).unwrap_or((0, 0, 0)));
        Palette {
            background: p(&c.background),
            text: p(&c.text),
            heading: p(&c.heading),
            link: p(&c.link),
            quote: p(&c.quote),
            code: p(&c.code),
            code_background: p(&c.code_background),
            list_marker: p(&c.list_marker),
            rule: p(&c.rule),
            table: p(&c.table),
            mark: p(&c.mark),
        }
    }
}

fn twips(points: f32) -> i32 {
    (points * 20.0).round() as i32
}

/// What to show for one tab.
pub struct RenderInput<'a> {
    pub text: &'a str,
    pub doc: Option<&'a Doc>,
    pub view: View,
    /// Byte range of the line holding the cursor, whose marks stay visible.
    pub reveal: Option<(usize, usize)>,
    /// Byte ranges hidden by folds.
    pub folds: &'a [(usize, usize)],
}

/// The style of a piece of text, with everything that nihil ever sets. Styles are compared to
/// find what has changed, so nothing else may set a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Style {
    /// `CFE_` flags: bold, italic, underline, strikeout and hidden.
    effects: u32,
    /// In twips.
    size: i32,
    color: u32,
    back: u32,
    code_font: bool,
    /// Of the whole line.
    heading: bool,
    quote: bool,
}

/// Settings that styles depend on but do not hold. If they change, all is styled again.
#[derive(Clone, Debug, PartialEq)]
struct Basis {
    font: String,
    code_font: String,
    font_size: f32,
    line_height: f32,
    tab_width: usize,
    space_before: f32,
    background: u32,
    text: u32,
}

/// The styling an editor has now, so that only differences need to be applied. RichEdit takes
/// long for each piece it formats: a whole note can take seconds.
pub struct Styled {
    basis: Basis,
    /// What the numbers in `cells` mean. The first is ordinary text.
    styles: Vec<Style>,
    cells: Vec<u16>,
    /// Newly typed 한글 has a font that RichEdit chose; see [`reset_fonts`].
    pub fonts_due: bool,
}

impl Styled {
    /// Must be told of every change to the text.
    pub fn follow_edit(&mut self, old: &str, new: &str) {
        restyle::follow_edit(&mut self.cells, old, new);
    }
}

fn basis(s: &Settings, pal: &Palette) -> Basis {
    Basis {
        font: s.editor.font.clone(),
        code_font: s.editor.code_font.clone(),
        font_size: s.editor.font_size as f32,
        line_height: s.editor.line_height as f32,
        tab_width: s.editor.tab_width as usize,
        space_before: s.markdown.headings.space_before as f32,
        background: pal.background,
        text: pal.text,
    }
}

fn body_style(s: &Settings, pal: &Palette) -> Style {
    Style {
        effects: 0,
        size: twips(s.editor.font_size),
        color: pal.text,
        back: pal.background,
        code_font: false,
        heading: false,
        quote: false,
    }
}

fn char_format(st: &Style, s: &Settings) -> CHARFORMAT2W {
    let font = if st.code_font {
        &s.editor.code_font
    } else {
        &s.editor.font
    };
    let mut cf = CHARFORMAT2W::new().face(font);
    cf.dwMask |= CFM_BOLD
        | CFM_ITALIC
        | CFM_UNDERLINE
        | CFM_STRIKEOUT
        | CFM_HIDDEN
        | CFM_COLOR
        | CFM_SIZE
        | CFM_BACKCOLOR;
    cf.dwEffects = st.effects;
    cf.yHeight = st.size;
    cf.crTextColor = st.color;
    cf.crBackColor = st.back;
    cf
}

fn line_format(heading: bool, quote: bool, s: &Settings) -> PARAFORMAT2 {
    let mut pf = PARAFORMAT2::new();
    pf.dwMask = PFM_LINESPACING | PFM_SPACEBEFORE | PFM_TABSTOPS | PFM_STARTINDENT;
    // Rule 5: dyLineSpacing / 20 is the spacing in lines.
    pf.bLineSpacingRule = 5;
    pf.dyLineSpacing = (s.editor.line_height * 20.0).round().max(20.0) as i32;
    pf.dySpaceBefore = if heading {
        twips(s.markdown.headings.space_before)
    } else {
        0
    };
    pf.dxStartIndent = if quote { 240 } else { 0 };
    // Tab stops every tab_width characters, estimating a character as half the font size.
    let step = twips(s.editor.font_size * 0.55 * s.editor.tab_width.max(1) as f32).max(20);
    pf.cTabCount = 32;
    for (i, t) in pf.rgxTabs.iter_mut().enumerate() {
        *t = step * (i as i32 + 1);
    }
    pf
}

/// Where the code font is used.
fn code_ranges(p: &Styled) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, &c) in p.cells.iter().enumerate() {
        if p.styles[c as usize].code_font {
            match out.last_mut() {
                Some(r) if r.1 == i => r.1 = i + 1,
                _ => out.push((i, i + 1)),
            }
        }
    }
    out
}

/// The styles of a note being worked out, one span on top of another.
struct Painter {
    styles: Vec<Style>,
    cells: Vec<u16>,
}

impl Painter {
    fn paint(&mut self, start: usize, end: usize, change: impl Fn(&mut Style)) {
        let mut last = None;
        let end = end.min(self.cells.len());
        for c in start.min(end)..end {
            let was = self.cells[c];
            self.cells[c] = match last {
                Some((from, to)) if from == was => to,
                _ => {
                    let mut st = self.styles[was as usize];
                    change(&mut st);
                    let to = self.number(st);
                    last = Some((was, to));
                    to
                }
            };
        }
    }

    fn number(&mut self, st: Style) -> u16 {
        let i = self.styles.iter().position(|x| *x == st);
        i.unwrap_or_else(|| {
            self.styles.push(st);
            self.styles.len() - 1
        }) as u16
    }
}

/// Shows the text in the view, styling only what differs from `styled`. Keeps the selection
/// and scroll position. Returns false if there was nothing to do.
pub fn render(
    ed: &Editor,
    input: &RenderInput,
    s: &Settings,
    pal: &Palette,
    styled: &mut Option<Styled>,
) -> bool {
    let len = ed.len();
    let basis = basis(s, pal);
    let old = styled
        .take()
        .filter(|o| o.basis == basis && o.cells.len() == len + 1 && o.styles.len() < 1000);
    let (styles, have, mut fonts_due) = match old {
        Some(o) => (o.styles, Some(o.cells), o.fonts_due),
        None => (vec![body_style(s, pal)], None, false),
    };
    let mut p = Painter {
        styles,
        cells: vec![0; len + 1],
    };
    if input.view == View::Formatted {
        if let Some(doc) = input.doc {
            paint_spans(&mut p, doc, input, s, pal);
        }
    }

    // Starting from plain text is less work when most of the note differs.
    let plain = vec![0; len + 1];
    let from_plain = restyle::differing(&plain, &p.cells);
    let (reset, have, runs) = match have {
        Some(have) => {
            let runs = restyle::differing(&have, &p.cells);
            if runs.len() <= from_plain.len() + 1 {
                (false, have, runs)
            } else {
                (true, plain, from_plain)
            }
        }
        None => (true, plain, from_plain),
    };
    let work = reset || !runs.is_empty();
    if work {
        // Styling everything also sets every font.
        fonts_due = !reset && (fonts_due || has_edited_cjk(input.text, &have));
        apply(ed, &p, &have, &runs, reset, s);
    }
    *styled = Some(Styled {
        basis,
        styles: p.styles,
        cells: p.cells,
        fonts_due,
    });
    work
}

/// True if an edited line has 한글 or other East Asian text.
fn has_edited_cjk(text: &str, have: &[u16]) -> bool {
    have.contains(&restyle::UNKNOWN)
        && text
            .encode_utf16()
            .zip(have)
            .any(|(u, &h)| h == restyle::UNKNOWN && u >= 0x1100)
}

/// RichEdit gives newly typed 한글 a font of its own, which makes the line taller. Only setting
/// the font of the whole text takes that back, so code then gets its font again. This takes
/// long in a long note, so it waits for a longer pause than other styling. With a lot of code
/// it would take too long, and the line stays taller until the note is opened again.
pub fn reset_fonts(ed: &Editor, styled: &mut Styled, s: &Settings) {
    styled.fonts_due = false;
    let code = code_ranges(styled);
    if code.len() > 40 {
        return;
    }
    let len = ed.len();
    keeping_place(ed, || {
        ed.format_all(&CHARFORMAT2W::new().face(&s.editor.font));
        let cf = CHARFORMAT2W::new().face(&s.editor.code_font);
        for (a, b) in code {
            ed.format_range(a, b.min(len), &cf);
        }
    });
}

fn apply(ed: &Editor, p: &Painter, have: &[u16], runs: &[Run], reset: bool, s: &Settings) {
    let len = have.len() - 1;
    let line = |n: u16| p.styles.get(n as usize).map(|st| (st.heading, st.quote));
    // Lines whose own format differs, joined where they follow each other.
    let mut lines: Vec<(usize, usize, (bool, bool))> = Vec::new();
    for r in runs {
        let want = line(r.style).unwrap_or_default();
        if have[r.start..r.end].iter().all(|&h| line(h) == Some(want)) {
            continue;
        }
        match lines.last_mut() {
            Some(l) if l.1 == r.start && l.2 == want => l.1 = r.end,
            _ => lines.push((r.start, r.end, want)),
        }
    }
    keeping_place(ed, || {
        if reset {
            ed.format_all(&char_format(&p.styles[0], s));
            ed.para_range(0, len, &line_format(false, false, s));
        }
        for r in runs {
            let cf = char_format(&p.styles[r.style as usize], s);
            ed.format_range(r.start, r.end.min(len), &cf);
        }
        for &(a, b, (heading, quote)) in &lines {
            // Up to the last character and not past it, which would take in the next line.
            let last = if b > len { len } else { b - 1 };
            ed.para_range(a, last.max(a), &line_format(heading, quote, s));
        }
    });
}

/// Runs `f`, which may move the selection, and puts the selection and scroll position back.
fn keeping_place(ed: &Editor, f: impl FnOnce()) {
    ed.quietly(|| {
        let sel = ed.selection();
        let mut scroll = POINTL { x: 0, y: 0 };
        crate::win::send(ed.hwnd, EM_GETSCROLLPOS, 0, &mut scroll as *mut _ as isize);

        f();

        ed.set_selection(sel.0, sel.1);
        crate::win::send(ed.hwnd, EM_SETSCROLLPOS, 0, &scroll as *const _ as isize);
        // Never type hidden text.
        if sel.0 == sel.1 {
            let mut cf = CHARFORMAT2W::new();
            cf.dwMask = CFM_HIDDEN;
            ed.set_typing_format(&cf);
        }
    });
    unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(ed.hwnd, std::ptr::null(), 1) };
}

fn paint_spans(p: &mut Painter, doc: &Doc, input: &RenderInput, s: &Settings, pal: &Palette) {
    let pos = Positions::new(input.text);
    let cp = |b: usize| pos.cp(b);
    // The whole line that holds a byte, with its line break.
    let line_of = |b: usize| {
        let t = input.text.as_bytes();
        let start = t[..b]
            .iter()
            .rposition(|&c| c == b'\n')
            .map_or(0, |i| i + 1);
        let end = t[b..].iter().position(|&c| c == b'\n');
        // The last line has the cell for the end of the text.
        let end = end.map_or(cp(t.len()) + 1, |i| cp(b + i + 1));
        (cp(start), end)
    };
    let code = |st: &mut Style, color: u32| {
        st.code_font = true;
        st.size = twips(s.editor.code_font_size);
        st.color = color;
    };
    let h = &s.markdown.headings;
    for span in &doc.spans {
        let (a, b) = (cp(span.start), cp(span.end));
        match span.kind {
            Kind::Mark => {}
            Kind::Heading(level) => {
                p.paint(a, b, |st| {
                    st.size = twips(s.editor.font_size * h.scale(level));
                    st.color = pal.heading;
                    st.effects &= !CFE_BOLD;
                    if h.bold {
                        st.effects |= CFE_BOLD;
                    }
                });
                let (a, b) = line_of(span.start);
                p.paint(a, b, |st| st.heading = true);
            }
            Kind::Bold => p.paint(a, b, |st| st.effects |= CFM_BOLD),
            Kind::Italic => p.paint(a, b, |st| st.effects |= CFM_ITALIC),
            Kind::Strike => p.paint(a, b, |st| st.effects |= CFM_STRIKEOUT),
            Kind::Code | Kind::CodeBlock => p.paint(a, b, |st| {
                code(st, pal.code);
                st.back = pal.code_background;
            }),
            Kind::Table => p.paint(a, b, |st| code(st, pal.table)),
            Kind::Link => p.paint(a, b, |st| {
                st.color = pal.link;
                if s.markdown.style.underline_links {
                    st.effects |= CFE_UNDERLINE;
                }
            }),
            Kind::Quote => {
                p.paint(a, b, |st| {
                    st.color = pal.quote;
                    if s.markdown.style.italic_quotes {
                        st.effects |= CFE_ITALIC;
                    }
                });
                let (a, b) = line_of(span.start);
                p.paint(a, b, |st| st.quote = true);
            }
            Kind::ListMarker => p.paint(a, b, |st| st.color = pal.list_marker),
            Kind::TaskBox { .. } => p.paint(a, b, |st| code(st, pal.list_marker)),
            Kind::Rule => p.paint(a, b, |st| st.color = pal.rule),
        }
    }
    // Marks last, so nothing above can make them visible again.
    for (s0, e0) in doc.marks() {
        let on_cursor_line = s.markdown.reveal_marks_on_current_line
            && input
                .reveal
                .is_some_and(|(ls, le)| s0 >= ls && e0 <= le + 1);
        if on_cursor_line {
            p.paint(cp(s0), cp(e0), |st| st.color = pal.mark);
        } else {
            p.paint(cp(s0), cp(e0), |st| st.effects |= CFM_HIDDEN);
        }
    }
    for &(a, b) in input.folds {
        p.paint(cp(a), cp(b), |st| st.effects |= CFM_HIDDEN);
    }
}
