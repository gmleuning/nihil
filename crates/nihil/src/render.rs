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

/// The format of ordinary text, also used for typing.
pub fn body_format(s: &Settings, pal: &Palette) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new().face(&s.editor.font);
    cf.dwMask |= CFM_BOLD
        | CFM_ITALIC
        | CFM_UNDERLINE
        | CFM_STRIKEOUT
        | CFM_HIDDEN
        | CFM_COLOR
        | CFM_SIZE
        | CFM_BACKCOLOR;
    cf.dwEffects = 0;
    cf.yHeight = twips(s.editor.font_size);
    cf.crTextColor = pal.text;
    cf.crBackColor = pal.background;
    cf
}

fn code_format(s: &Settings, pal: &Palette, color: u32, back: bool) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new().face(&s.editor.code_font);
    cf.dwMask |= CFM_SIZE | CFM_COLOR;
    cf.yHeight = twips(s.editor.code_font_size);
    cf.crTextColor = color;
    if back {
        cf.dwMask |= CFM_BACKCOLOR;
        cf.crBackColor = pal.code_background;
    }
    cf
}

fn color(c: u32) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = CFM_COLOR;
    cf.crTextColor = c;
    cf
}

fn effect(mask: u32) -> CHARFORMAT2W {
    let mut cf = CHARFORMAT2W::new();
    cf.dwMask = mask;
    cf.dwEffects = mask;
    cf
}

fn base_paragraph(s: &Settings) -> PARAFORMAT2 {
    let mut pf = PARAFORMAT2::new();
    pf.dwMask = PFM_LINESPACING | PFM_SPACEBEFORE | PFM_TABSTOPS | PFM_STARTINDENT;
    // Rule 5: dyLineSpacing / 20 is the spacing in lines.
    pf.bLineSpacingRule = 5;
    pf.dyLineSpacing = (s.editor.line_height * 20.0).round().max(20.0) as i32;
    pf.dySpaceBefore = 0;
    pf.dxStartIndent = 0;
    // Tab stops every tab_width characters, estimating a character as half the font size.
    let step = twips(s.editor.font_size * 0.55 * s.editor.tab_width.max(1) as f32).max(20);
    pf.cTabCount = 32;
    for (i, t) in pf.rgxTabs.iter_mut().enumerate() {
        *t = step * (i as i32 + 1);
    }
    pf
}

/// Applies the view to the editor. Keeps the selection and scroll position.
pub fn render(ed: &Editor, input: &RenderInput, s: &Settings, pal: &Palette) {
    let pos = Positions::new(input.text);
    let cp = |b: usize| pos.cp(b);
    ed.quietly(|| {
        let sel = ed.selection();
        let mut scroll = POINTL { x: 0, y: 0 };
        crate::win::send(ed.hwnd, EM_GETSCROLLPOS, 0, &mut scroll as *mut _ as isize);

        ed.format_all(&body_format(s, pal));
        let len = ed.len();
        ed.para_range(0, len, &base_paragraph(s));

        if input.view == View::Formatted {
            if let Some(doc) = input.doc {
                apply_spans(ed, doc, input, s, pal, &cp);
                for &(a, b) in input.folds {
                    ed.format_range(cp(a), cp(b), &effect(CFM_HIDDEN));
                }
            }
        }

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

fn apply_spans(
    ed: &Editor,
    doc: &Doc,
    input: &RenderInput,
    s: &Settings,
    pal: &Palette,
    cp: &dyn Fn(usize) -> usize,
) {
    let h = &s.markdown.headings;
    for span in &doc.spans {
        let (a, b) = (cp(span.start), cp(span.end));
        match span.kind {
            Kind::Mark => {}
            Kind::Heading(level) => {
                let mut cf = CHARFORMAT2W::new();
                cf.dwMask = CFM_SIZE | CFM_COLOR | CFM_BOLD;
                cf.yHeight = twips(s.editor.font_size * h.scale(level));
                cf.crTextColor = pal.heading;
                cf.dwEffects = if h.bold { CFE_BOLD } else { 0 };
                ed.format_range(a, b, &cf);
                let mut pf = PARAFORMAT2::new();
                pf.dwMask = PFM_SPACEBEFORE;
                pf.dySpaceBefore = twips(h.space_before);
                ed.para_range(a, a, &pf);
            }
            Kind::Bold => ed.format_range(a, b, &effect(CFM_BOLD)),
            Kind::Italic => ed.format_range(a, b, &effect(CFM_ITALIC)),
            Kind::Strike => ed.format_range(a, b, &effect(CFM_STRIKEOUT)),
            Kind::Code | Kind::CodeBlock => {
                ed.format_range(a, b, &code_format(s, pal, pal.code, true))
            }
            Kind::Table => ed.format_range(a, b, &code_format(s, pal, pal.table, false)),
            Kind::Link => {
                let mut cf = color(pal.link);
                if s.markdown.style.underline_links {
                    cf.dwMask |= CFM_UNDERLINE;
                    cf.dwEffects |= CFE_UNDERLINE;
                }
                ed.format_range(a, b, &cf);
            }
            Kind::Quote => {
                let mut cf = color(pal.quote);
                if s.markdown.style.italic_quotes {
                    cf.dwMask |= CFM_ITALIC;
                    cf.dwEffects |= CFE_ITALIC;
                }
                ed.format_range(a, b, &cf);
                let mut pf = PARAFORMAT2::new();
                pf.dwMask = PFM_STARTINDENT;
                pf.dxStartIndent = 240;
                ed.para_range(a, a, &pf);
            }
            Kind::ListMarker | Kind::TaskBox { .. } => {
                let mut cf = color(pal.list_marker);
                if matches!(span.kind, Kind::TaskBox { .. }) {
                    cf = code_format(s, pal, pal.list_marker, false);
                }
                ed.format_range(a, b, &cf);
            }
            Kind::Rule => ed.format_range(a, b, &color(pal.rule)),
        }
    }
    // Marks last, so nothing above can make them visible again.
    for (s0, e0) in doc.marks() {
        let on_cursor_line = s.markdown.reveal_marks_on_current_line
            && input
                .reveal
                .is_some_and(|(ls, le)| s0 >= ls && e0 <= le + 1);
        if on_cursor_line {
            ed.format_range(cp(s0), cp(e0), &color(pal.mark));
        } else {
            ed.format_range(cp(s0), cp(e0), &effect(CFM_HIDDEN));
        }
    }
}
