//! RichEdit, the text control Notepad uses (README section 12).
//!
//! `windows-sys` does not cover RichEdit, so its messages and structures are declared here
//! from Microsoft's `richedit.h` and `tom.h`.
//!
//! Text in RichEdit uses a single `\r` per line break, and character positions count
//! UTF-16 units. [`Editor::text`] returns the text with `\n` breaks, which has the same
//! length in UTF-16 units, so positions carry over one for one.

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use crate::win::*;
use nihil_core::utf16::OffsetMap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "RICHEDIT50W";

const WM_USER: u32 = 0x0400;
pub const EM_GETSEL: u32 = 0x00B0;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_LINESCROLL: u32 = 0x00B6;
pub const EM_SCROLLCARET: u32 = 0x00B7;
pub const EM_SETMODIFY: u32 = 0x00B9;
pub const EM_GETLINECOUNT: u32 = 0x00BA;
pub const EM_LINEINDEX: u32 = 0x00BB;
pub const EM_GETRECT: u32 = 0x00B2;
pub const EM_SETRECT: u32 = 0x00B3;
pub const EM_REPLACESEL: u32 = 0x00C2;
pub const EM_LINEFROMCHAR: u32 = 0x00C9;
pub const EM_UNDO: u32 = 0x00C7;
pub const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
pub const EM_SETREADONLY: u32 = 0x00CF;
pub const EM_POSFROMCHAR: u32 = 0x00D6;
pub const EM_CHARFROMPOS: u32 = 0x00D7;
pub const EM_EXLIMITTEXT: u32 = WM_USER + 53;
pub const EM_EXLINEFROMCHAR: u32 = WM_USER + 54;
pub const EM_EXSETSEL: u32 = WM_USER + 55;
pub const EM_EXGETSEL: u32 = WM_USER + 52;
pub const EM_GETOLEINTERFACE: u32 = WM_USER + 60;
pub const EM_PASTESPECIAL: u32 = WM_USER + 64;
pub const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
pub const EM_SETCHARFORMAT: u32 = WM_USER + 68;
pub const EM_SETEVENTMASK: u32 = WM_USER + 69;
pub const EM_SETPARAFORMAT: u32 = WM_USER + 71;
pub const EM_SETTARGETDEVICE: u32 = WM_USER + 72;
pub const EM_SETOPTIONS: u32 = WM_USER + 77;
pub const EM_REDO: u32 = WM_USER + 84;
pub const EM_CANUNDO: u32 = 0x00C6;
pub const EM_CANREDO: u32 = WM_USER + 85;
pub const EM_SETTEXTMODE: u32 = WM_USER + 89;
pub const EM_AUTOURLDETECT: u32 = WM_USER + 91;
pub const EM_GETTEXTEX: u32 = WM_USER + 94;
pub const EM_GETTEXTLENGTHEX: u32 = WM_USER + 95;
pub const EM_SETTEXTEX: u32 = WM_USER + 97;
pub const EM_GETSCROLLPOS: u32 = WM_USER + 221;
pub const EM_SETSCROLLPOS: u32 = WM_USER + 222;
pub const EM_GETZOOM: u32 = WM_USER + 224;
pub const EM_SETZOOM: u32 = WM_USER + 225;

pub const ENM_CHANGE: u32 = 0x0000_0001;
pub const ENM_SELCHANGE: u32 = 0x0008_0000;
// Sent by Windows 8 and later.
pub const ENM_STARTCOMPOSITION: u32 = 0x1000_0000;
pub const ENM_ENDCOMPOSITION: u32 = 0x2000_0000;
pub const EN_STARTCOMPOSITION: u32 = 0x0713;
pub const EN_ENDCOMPOSITION: u32 = 0x0714;
pub const EN_CHANGE: u32 = 0x0300;
pub const EN_SELCHANGE: u32 = 0x0702;

pub const CFM_BOLD: u32 = 0x0000_0001;
pub const CFM_ITALIC: u32 = 0x0000_0002;
pub const CFM_UNDERLINE: u32 = 0x0000_0004;
pub const CFM_STRIKEOUT: u32 = 0x0000_0008;
pub const CFM_LINK: u32 = 0x0000_0020;
pub const CFM_HIDDEN: u32 = 0x0000_0100;
pub const CFM_BACKCOLOR: u32 = 0x0400_0000;
pub const CFM_FACE: u32 = 0x2000_0000;
pub const CFM_COLOR: u32 = 0x4000_0000;
pub const CFM_SIZE: u32 = 0x8000_0000;
pub const CFE_BOLD: u32 = 0x0001;
pub const CFE_ITALIC: u32 = 0x0002;
pub const CFE_UNDERLINE: u32 = 0x0004;
pub const CFE_STRIKEOUT: u32 = 0x0008;
pub const CFE_HIDDEN: u32 = 0x0100;
pub const SCF_DEFAULT: usize = 0;
pub const SCF_SELECTION: usize = 1;
pub const SCF_ALL: usize = 4;

pub const PFM_TABSTOPS: u32 = 0x0000_0010;
pub const PFM_SPACEBEFORE: u32 = 0x0000_0040;
pub const PFM_LINESPACING: u32 = 0x0000_0100;
pub const PFM_STARTINDENT: u32 = 0x0000_0001;
pub const PFM_OFFSET: u32 = 0x0000_0004;

pub const TM_PLAINTEXT: usize = 1;
pub const TM_RICHTEXT: usize = 2;
pub const TM_MULTILEVELUNDO: usize = 8;
pub const TM_MULTICODEPAGE: usize = 32;

pub const ECOOP_OR: usize = 2;
pub const ECO_NOHIDESEL: isize = 0x0000_0100;

const CP_UTF16: u32 = 1200;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CHARRANGE {
    pub cpMin: i32,
    pub cpMax: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CHARFORMAT2W {
    pub cbSize: u32,
    pub dwMask: u32,
    pub dwEffects: u32,
    pub yHeight: i32,
    pub yOffset: i32,
    pub crTextColor: u32,
    pub bCharSet: u8,
    pub bPitchAndFamily: u8,
    pub szFaceName: [u16; 32],
    pub wWeight: u16,
    pub sSpacing: i16,
    pub crBackColor: u32,
    pub lcid: u32,
    pub dwCookie: u32,
    pub sStyle: i16,
    pub wKerning: u16,
    pub bUnderlineType: u8,
    pub bAnimation: u8,
    pub bRevAuthor: u8,
    pub bUnderlineColor: u8,
}

impl CHARFORMAT2W {
    pub fn new() -> Self {
        let mut cf: Self = unsafe { std::mem::zeroed() };
        cf.cbSize = std::mem::size_of::<Self>() as u32;
        cf
    }

    pub fn face(mut self, name: &str) -> Self {
        let w: Vec<u16> = name.encode_utf16().take(31).collect();
        self.szFaceName = [0; 32];
        self.szFaceName[..w.len()].copy_from_slice(&w);
        self.dwMask |= CFM_FACE;
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PARAFORMAT2 {
    pub cbSize: u32,
    pub dwMask: u32,
    pub wNumbering: u16,
    pub wEffects: u16,
    pub dxStartIndent: i32,
    pub dxRightIndent: i32,
    pub dxOffset: i32,
    pub wAlignment: u16,
    pub cTabCount: i16,
    pub rgxTabs: [i32; 32],
    pub dySpaceBefore: i32,
    pub dySpaceAfter: i32,
    pub dyLineSpacing: i32,
    pub sStyle: i16,
    pub bLineSpacingRule: u8,
    pub bOutlineLevel: u8,
    pub wShadingWeight: u16,
    pub wShadingStyle: u16,
    pub wNumberingStart: u16,
    pub wNumberingStyle: u16,
    pub wNumberingTab: u16,
    pub wBorderSpace: u16,
    pub wBorderWidth: u16,
    pub wBorders: u16,
}

impl PARAFORMAT2 {
    pub fn new() -> Self {
        let mut pf: Self = unsafe { std::mem::zeroed() };
        pf.cbSize = std::mem::size_of::<Self>() as u32;
        pf
    }
}

#[repr(C)]
struct GETTEXTEX {
    cb: u32,
    flags: u32,
    codepage: u32,
    lpDefaultChar: *const u8,
    lpUsedDefChar: *mut i32,
}

#[repr(C)]
struct GETTEXTLENGTHEX {
    flags: u32,
    codepage: u32,
}

#[repr(C)]
struct SETTEXTEX {
    flags: u32,
    codepage: u32,
}

#[repr(C)]
pub struct POINTL {
    pub x: i32,
    pub y: i32,
}

/// ITextDocument from the Text Object Model, reached through EM_GETOLEINTERFACE.
/// Only the methods nihil needs are called, by their place in the interface's table.
const IID_ITEXTDOCUMENT: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x8CC497C0,
    data2: 0xA1DF,
    data3: 0x11CE,
    data4: [0x80, 0x98, 0x00, 0xAA, 0x00, 0x47, 0xBE, 0x5D],
};
const TOM_SUSPEND: i32 = -9999995;
const TOM_RESUME: i32 = -9999994;

type QueryInterfaceFn = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    *const windows_sys::core::GUID,
    *mut *mut core::ffi::c_void,
) -> i32;
type ReleaseFn = unsafe extern "system" fn(*mut core::ffi::c_void) -> u32;
type LongOutFn = unsafe extern "system" fn(*mut core::ffi::c_void, *mut i32) -> i32;
type UndoFn = unsafe extern "system" fn(*mut core::ffi::c_void, i32, *mut i32) -> i32;

const VT_RELEASE: usize = 2;
const VT_FREEZE: usize = 18;
const VT_UNFREEZE: usize = 19;
const VT_UNDO: usize = 22;

/// A RichEdit control holding one tab's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Editor {
    pub hwnd: HWND,
    doc: *mut core::ffi::c_void,
}

impl Editor {
    pub fn create(parent: HWND, id: usize) -> Editor {
        let style = WS_VSCROLL
            | WS_HSCROLL
            | ES_MULTILINE as u32
            | ES_AUTOVSCROLL as u32
            | ES_NOHIDESEL as u32
            | ES_WANTRETURN as u32
            | WS_CLIPCHILDREN;
        let hwnd = child(parent, CLASS, "", style, 0, id);
        send(
            hwnd,
            EM_SETTEXTMODE,
            TM_RICHTEXT | TM_MULTILEVELUNDO | TM_MULTICODEPAGE,
            0,
        );
        send(hwnd, EM_EXLIMITTEXT, 0, 0x7FFF_FFFE);
        send(hwnd, EM_AUTOURLDETECT, 0, 0);
        send(
            hwnd,
            EM_SETEVENTMASK,
            0,
            (ENM_CHANGE | ENM_SELCHANGE | ENM_STARTCOMPOSITION | ENM_ENDCOMPOSITION) as isize,
        );
        let mut doc = std::ptr::null_mut();
        unsafe {
            let mut ole: *mut core::ffi::c_void = std::ptr::null_mut();
            send(hwnd, EM_GETOLEINTERFACE, 0, &mut ole as *mut _ as isize);
            if !ole.is_null() {
                let vt = *(ole as *const *const usize);
                let qi: QueryInterfaceFn = std::mem::transmute(*vt);
                qi(ole, &IID_ITEXTDOCUMENT, &mut doc);
                let release: ReleaseFn = std::mem::transmute(*vt.add(VT_RELEASE));
                release(ole);
            }
        }
        Editor { hwnd, doc }
    }

    /// An editor handle without the Text Object Model, for messages only.
    pub fn from_hwnd(hwnd: HWND) -> Editor {
        Editor {
            hwnd,
            doc: std::ptr::null_mut(),
        }
    }

    pub fn destroy(&mut self) {
        unsafe {
            if !self.doc.is_null() {
                let vt = *(self.doc as *const *const usize);
                let release: ReleaseFn = std::mem::transmute(*vt.add(VT_RELEASE));
                release(self.doc);
                self.doc = std::ptr::null_mut();
            }
            DestroyWindow(self.hwnd);
        }
    }

    fn tom(&self, slot: usize, arg: Option<i32>) {
        if self.doc.is_null() {
            return;
        }
        unsafe {
            let vt = *(self.doc as *const *const usize);
            let mut out = 0i32;
            match arg {
                Some(a) => {
                    let f: UndoFn = std::mem::transmute(*vt.add(slot));
                    f(self.doc, a, &mut out);
                }
                None => {
                    let f: LongOutFn = std::mem::transmute(*vt.add(slot));
                    f(self.doc, &mut out);
                }
            }
        }
    }

    /// Runs `f` with drawing frozen, undo suspended and notifications off, so that
    /// formatting for display is neither an edit nor visible half-done (README 7.4).
    pub fn quietly(&self, f: impl FnOnce()) {
        let mask = send(self.hwnd, EM_SETEVENTMASK, 0, 0);
        self.tom(VT_FREEZE, None);
        self.tom(VT_UNDO, Some(TOM_SUSPEND));
        f();
        self.tom(VT_UNDO, Some(TOM_RESUME));
        self.tom(VT_UNFREEZE, None);
        send(self.hwnd, EM_SETEVENTMASK, 0, mask);
    }

    /// True while the input method holds a syllable that is not finished.
    pub fn has_composition_string(&self) -> bool {
        use windows_sys::Win32::UI::Input::Ime::*;
        unsafe {
            let imc = ImmGetContext(self.hwnd);
            if imc.is_null() {
                return false;
            }
            let n = ImmGetCompositionStringW(imc, GCS_COMPSTR, std::ptr::null_mut(), 0);
            ImmReleaseContext(self.hwnd, imc);
            n > 0
        }
    }

    /// Finishes the syllable being composed, where it stands. Must be called before nihil
    /// moves the selection: finishing it later puts it in place of whatever is selected
    /// then, which can be the whole note.
    pub fn finish_composition(&self) {
        use windows_sys::Win32::UI::Input::Ime::*;
        unsafe {
            let imc = ImmGetContext(self.hwnd);
            if !imc.is_null() {
                ImmNotifyIME(imc, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
                ImmReleaseContext(self.hwnd, imc);
            }
        }
    }

    pub fn len(&self) -> usize {
        let gtl = GETTEXTLENGTHEX {
            flags: 0x8 | 0x2,
            codepage: CP_UTF16,
        }; // GTL_NUMCHARS | GTL_PRECISE
        send(self.hwnd, EM_GETTEXTLENGTHEX, &gtl as *const _ as usize, 0).max(0) as usize
    }

    /// The text with `\n` line breaks.
    pub fn text(&self) -> String {
        let n = self.len();
        let mut buf = vec![0u16; n + 1];
        let gt = GETTEXTEX {
            cb: ((n + 1) * 2) as u32,
            flags: 0,
            codepage: CP_UTF16,
            lpDefaultChar: std::ptr::null(),
            lpUsedDefChar: std::ptr::null_mut(),
        };
        let got = send(
            self.hwnd,
            EM_GETTEXTEX,
            &gt as *const _ as usize,
            buf.as_mut_ptr() as isize,
        )
        .max(0) as usize;
        buf.truncate(got.min(n));
        for u in buf.iter_mut() {
            if *u == b'\r' as u16 {
                *u = b'\n' as u16;
            }
        }
        String::from_utf16_lossy(&buf)
    }

    /// Replaces all text, clearing undo.
    pub fn set_text(&self, text: &str) {
        let st = SETTEXTEX {
            flags: 0,
            codepage: CP_UTF16,
        };
        let w = wide(text);
        self.quietly(|| {
            send(
                self.hwnd,
                EM_SETTEXTEX,
                &st as *const _ as usize,
                w.as_ptr() as isize,
            );
        });
        // A new text has no undo history.
        send(self.hwnd, 0x00CD /* EM_EMPTYUNDOBUFFER */, 0, 0);
    }

    /// Replaces the selection as one undoable step.
    pub fn replace_selection(&self, s: &str) {
        let w = wide(s);
        send(self.hwnd, EM_REPLACESEL, 1, w.as_ptr() as isize);
    }

    pub fn selection(&self) -> (usize, usize) {
        let mut cr = CHARRANGE { cpMin: 0, cpMax: 0 };
        send(self.hwnd, EM_EXGETSEL, 0, &mut cr as *mut _ as isize);
        (cr.cpMin.max(0) as usize, cr.cpMax.max(0) as usize)
    }

    pub fn set_selection(&self, start: usize, end: usize) {
        let cr = CHARRANGE {
            cpMin: start as i32,
            cpMax: end as i32,
        };
        send(self.hwnd, EM_EXSETSEL, 0, &cr as *const _ as isize);
    }

    pub fn scroll_caret(&self) {
        send(self.hwnd, EM_SCROLLCARET, 0, 0);
    }

    pub fn line_from_char(&self, pos: usize) -> usize {
        send(self.hwnd, EM_EXLINEFROMCHAR, 0, pos as isize).max(0) as usize
    }

    pub fn line_index(&self, line: usize) -> Option<usize> {
        let r = send(self.hwnd, EM_LINEINDEX, line, 0);
        (r >= 0).then_some(r as usize)
    }

    pub fn first_visible_line(&self) -> usize {
        send(self.hwnd, EM_GETFIRSTVISIBLELINE, 0, 0).max(0) as usize
    }

    pub fn scroll_to_line(&self, line: usize) {
        let cur = self.first_visible_line() as isize;
        send(self.hwnd, EM_LINESCROLL, 0, line as isize - cur);
    }

    /// Applies a character format to a range (in UTF-16 units).
    pub fn format_range(&self, start: usize, end: usize, cf: &CHARFORMAT2W) {
        if end <= start {
            return;
        }
        self.set_selection(start, end);
        send(
            self.hwnd,
            EM_SETCHARFORMAT,
            SCF_SELECTION,
            cf as *const _ as isize,
        );
    }

    pub fn format_all(&self, cf: &CHARFORMAT2W) {
        send(
            self.hwnd,
            EM_SETCHARFORMAT,
            SCF_ALL,
            cf as *const _ as isize,
        );
    }

    /// Sets the format used for the next typed character at an empty selection.
    pub fn set_typing_format(&self, cf: &CHARFORMAT2W) {
        send(
            self.hwnd,
            EM_SETCHARFORMAT,
            SCF_SELECTION,
            cf as *const _ as isize,
        );
    }

    pub fn para_range(&self, start: usize, end: usize, pf: &PARAFORMAT2) {
        self.set_selection(start, end);
        send(self.hwnd, EM_SETPARAFORMAT, 0, pf as *const _ as isize);
    }

    pub fn set_background(&self, color: u32) {
        send(self.hwnd, EM_SETBKGNDCOLOR, 0, color as isize);
    }

    pub fn set_word_wrap(&self, wrap: bool) {
        send(self.hwnd, EM_SETTARGETDEVICE, 0, if wrap { 0 } else { 1 });
    }

    pub fn set_read_only(&self, ro: bool) {
        send(self.hwnd, EM_SETREADONLY, ro as usize, 0);
    }

    pub fn set_zoom(&self, percent: u32) {
        send(self.hwnd, EM_SETZOOM, percent as usize, 100);
    }

    pub fn undo(&self) {
        send(self.hwnd, EM_UNDO, 0, 0);
    }

    pub fn redo(&self) {
        send(self.hwnd, EM_REDO, 0, 0);
    }

    pub fn paste_plain(&self) {
        const CF_UNICODETEXT: usize = 13;
        send(self.hwnd, EM_PASTESPECIAL, CF_UNICODETEXT, 0);
    }

    /// The top-left corner of a character, in client coordinates.
    pub fn pos_from_char(&self, pos: usize) -> (i32, i32) {
        let mut pt = POINTL { x: 0, y: 0 };
        send(
            self.hwnd,
            EM_POSFROMCHAR,
            &mut pt as *mut _ as usize,
            pos as isize,
        );
        (pt.x, pt.y)
    }

    pub fn char_from_pos(&self, x: i32, y: i32) -> usize {
        let pt = POINTL { x, y };
        send(self.hwnd, EM_CHARFROMPOS, 0, &pt as *const _ as isize).max(0) as usize
    }

    /// Leaves a strip on the left for fold arrows.
    pub fn set_left_gutter(&self, px: i32) {
        let r = client_rect(self.hwnd);
        let rc = RECT {
            left: r.left + px,
            top: r.top + 2,
            right: r.right - 2,
            bottom: r.bottom,
        };
        send(self.hwnd, EM_SETRECT, 0, &rc as *const _ as isize);
    }
}

/// Converts byte ranges from nihil-core into RichEdit positions.
pub struct Positions(pub OffsetMap);

impl Positions {
    pub fn new(text: &str) -> Positions {
        Positions(OffsetMap::new(text))
    }

    pub fn cp(&self, byte: usize) -> usize {
        self.0.to_utf16(byte)
    }

    pub fn byte(&self, cp: usize) -> usize {
        self.0.to_byte(cp)
    }
}
