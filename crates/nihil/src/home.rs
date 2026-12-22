//! The start page: the session folder at a glance, in the main window where the editor
//! goes. Open notes come first (X shuts one), then shut notes (click to reopen, the bin
//! deletes for good). It shows when nihil starts, when the last tab closes, and from the
//! logo at the left of the tab strip or the start page shortcut.

use crate::app::{app, same_path};
use crate::chrome::{self, argb, cref, G};
use crate::dialogs;
use crate::win::*;
use nihil_core::actions::Action;
use std::path::PathBuf;
use std::time::SystemTime;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "nihil.Home";

/// The logo at the top of the page, black strokes for light themes and white for dark.
static LOGO_LIGHT: &[u8] = include_bytes!("../../../assets/logo/home-light.png");
static LOGO_DARK: &[u8] = include_bytes!("../../../assets/logo/home-dark.png");
static mut LOGOS: [*mut GpBitmap; 2] = [std::ptr::null_mut(); 2];

/// The logo as a GDI+ image, made once. Its stream stays alive with it, as GDI+ needs.
fn logo(dark: bool) -> Option<(*mut GpImage, u32, u32)> {
    let i = dark as usize;
    unsafe {
        let slot = &mut *std::ptr::addr_of_mut!(LOGOS[i]);
        if slot.is_null() {
            let bytes = if dark { LOGO_DARK } else { LOGO_LIGHT };
            let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
            if stream.is_null() {
                return None;
            }
            let mut b = std::ptr::null_mut();
            if GdipCreateBitmapFromStream(stream, &mut b) != 0 || b.is_null() {
                return None;
            }
            *slot = b;
        }
        let img = *slot as *mut GpImage;
        let (mut w, mut h) = (0u32, 0u32);
        GdipGetImageWidth(img, &mut w);
        GdipGetImageHeight(img, &mut h);
        (w > 0 && h > 0).then_some((img, w, h))
    }
}

pub struct Row {
    pub path: PathBuf,
    pub open: bool,
    pub name: String,
    pub modified: Option<SystemTime>,
    /// For a working copy: the file it belongs to.
    pub belongs: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Row(usize),
    /// The X on an open note: shut it.
    Shut(usize),
    /// The bin on a shut note: delete it for good.
    Delete(usize),
    NewNote,
    OpenFolder,
    /// The "Shut" heading: shows or hides the shut notes.
    ShutHeading,
}

#[derive(Default)]
pub struct State {
    pub rows: Vec<Row>,
    pub items: Vec<(Part, RECT)>,
    pub hot: Option<Part>,
    pub sel: Option<usize>,
    pub scroll: i32,
    pub content_h: i32,
    pub tracking: bool,
    /// Where the logo goes, in content coordinates.
    logo: RECT,
    /// Section headings, in content coordinates: (text, top).
    heads: Vec<(String, i32)>,
    /// Whether the shut notes are listed. They start hidden each time the page opens.
    pub shut_shown: bool,
}

pub fn register_class() {
    unsafe {
        let class = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance(),
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);
    }
}

pub fn create(parent: HWND) -> HWND {
    let h = child(parent, CLASS, "", WS_TABSTOP, 0, 0);
    show(h, false);
    h
}

fn scale(hwnd: HWND, px: i32) -> i32 {
    (px as f32 * dpi_scale(hwnd)).round() as i32
}

fn win_of(hwnd: HWND) -> Option<usize> {
    let a = app();
    a.windows.iter().position(|w| w.ui.home == hwnd)
}

/// Re-reads the session folder: the page always shows what is on disk.
pub fn refresh(wi: usize) {
    let a = app();
    let Some(w) = a.windows.get(wi) else { return };
    if !w.home {
        return;
    }
    let listing = a.session.list().unwrap_or_default();
    // Open notes in tab order (this window's first), then any without a tab.
    let mut tab_files: Vec<(PathBuf, String)> = Vec::new();
    let order = std::iter::once(wi).chain((0..a.windows.len()).filter(|i| *i != wi));
    for i in order {
        for t in &a.windows[i].tabs {
            if let Some(f) = &t.file {
                let belongs = t
                    .original
                    .as_ref()
                    .map(|o| o.display().to_string())
                    .unwrap_or_default();
                tab_files.push((f.clone(), belongs));
            }
        }
    }
    let mut rows = Vec::new();
    for (f, belongs) in &tab_files {
        if let Some(e) = listing.open.iter().find(|e| same_path(&e.path, f)) {
            rows.push(Row {
                path: e.path.clone(),
                open: true,
                name: e.name.clone(),
                modified: e.modified,
                belongs: belongs.clone(),
            });
        }
    }
    for e in &listing.open {
        if !rows.iter().any(|r| same_path(&r.path, &e.path)) {
            rows.push(Row {
                path: e.path.clone(),
                open: true,
                name: e.name.clone(),
                modified: e.modified,
                belongs: String::new(),
            });
        }
    }
    // Most recently shut first (closing a tab keeps its file's time, so the index's list
    // of shut notes comes first), then the rest by when they were last edited.
    let mut shut: Vec<_> = listing.shut.iter().collect();
    let recent = &a.index.recently_shut;
    let rank = |name: &str| recent.iter().rposition(|n| n == name);
    shut.sort_by(|x, y| match (rank(&x.name), rank(&y.name)) {
        (Some(i), Some(j)) => j.cmp(&i),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => y.modified.cmp(&x.modified),
    });
    for e in shut {
        let belongs = a
            .index
            .unsaved_originals
            .iter()
            .find(|u| u.file == e.name)
            .map(|u| format!("{} (not saved there)", u.original))
            .unwrap_or_default();
        rows.push(Row {
            path: e.path.clone(),
            open: false,
            name: e.name.clone(),
            modified: e.modified,
            belongs,
        });
    }
    let st = &mut a.windows[wi].ui.home_state;
    let keep = st.sel.and_then(|i| st.rows.get(i)).map(|r| r.path.clone());
    st.rows = rows;
    st.sel = keep.and_then(|p| st.rows.iter().position(|r| same_path(&r.path, &p)));
    let hwnd = a.windows[wi].ui.home;
    lay_out(wi);
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}

/// Places every row and button, in content coordinates (before scrolling).
pub fn lay_out(wi: usize) {
    let a = app();
    let w = &mut a.windows[wi];
    let hwnd = w.ui.home;
    let font = w.ui.chrome.font;
    let small = w.ui.chrome.small_font;
    let s = |px| scale(hwnd, px);
    let r = client_rect(hwnd);
    let col_w = (r.right - s(48)).clamp(s(200), s(760));
    let left = (r.right - col_w) / 2;
    let right = left + col_w;
    let st = &mut w.ui.home_state;
    st.items.clear();
    st.heads.clear();
    let row_h = s(36);
    let mut y = s(36);
    st.logo = rect(0, 0, 0, 0);
    if let Some((_, lw, lh)) = logo(a.dark) {
        let h = s(84);
        let w = (h as i64 * lw as i64 / lh as i64) as i32;
        let x = (r.right - w) / 2;
        st.logo = rect(x, y, x + w, y + h);
        y += h + s(44);
    }
    // Buttons on the first heading's line, at the right.
    let nb = chrome::text_width(hwnd, font, "Open folder") + s(20);
    let nn = chrome::text_width(hwnd, font, "New note") + s(40);
    st.items
        .push((Part::OpenFolder, rect(right - nb, y - s(4), right, y + s(28))));
    st.items.push((
        Part::NewNote,
        rect(right - nb - s(6) - nn, y - s(4), right - nb - s(6), y + s(28)),
    ));
    let open_n = st.rows.iter().filter(|r| r.open).count();
    let shut_n = st.rows.len() - open_n;
    st.heads.push((format!("Open  ·  {open_n}"), y));
    y += s(40);
    if open_n == 0 {
        st.heads.push(("Nothing open. New note starts one.".into(), y));
        y += row_h;
    }
    let push_row = |st: &mut State, i: usize, y: i32| {
        let rr = rect(left, y, right, y + row_h);
        let b = s(28);
        let br = rect(
            right - s(4) - b,
            y + (row_h - b) / 2,
            right - s(4),
            y + (row_h - b) / 2 + b,
        );
        if st.rows[i].open {
            st.items.push((Part::Shut(i), br));
        } else {
            st.items.push((Part::Delete(i), br));
        }
        st.items.push((Part::Row(i), rr));
    };
    for i in 0..open_n {
        push_row(st, i, y);
        y += row_h;
    }
    if shut_n > 0 {
        y += s(24);
        let text = format!("Shut  ·  {shut_n}");
        let tw = chrome::text_width(hwnd, small, &text);
        st.heads.push((text, y));
        st.items.push((
            Part::ShutHeading,
            rect(left, y - s(4), left + s(32) + tw + s(10), y + s(28)),
        ));
        y += s(40);
        if st.shut_shown {
            for i in open_n..st.rows.len() {
                push_row(st, i, y);
                y += row_h;
            }
        } else if st.sel.is_some_and(|i| i >= open_n) {
            st.sel = None;
        }
    }
    st.content_h = y + s(36);
    st.scroll = st.scroll.clamp(0, (st.content_h - r.bottom).max(0));
}

fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

fn part_at(wi: usize, x: i32, y: i32) -> Option<Part> {
    let st = &app().windows[wi].ui.home_state;
    let y = y + st.scroll;
    st.items
        .iter()
        .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
        .map(|(p, _)| *p)
}

fn row_of(p: Part) -> Option<usize> {
    match p {
        Part::Row(i) | Part::Shut(i) | Part::Delete(i) => Some(i),
        _ => None,
    }
}

unsafe fn paint(wi: usize, hdc_out: HDC) {
    let a = app();
    let w = &a.windows[wi];
    let hwnd = w.ui.home;
    let st = &w.ui.home_state;
    let col = chrome::colors();
    let pal = a.palette;
    let rc = client_rect(hwnd);
    let (width, height) = (rc.right.max(1), rc.bottom.max(1));
    let k = dpi_scale(hwnd);
    let s = |px| scale(hwnd, px);
    // The palette holds COLORREFs (0x00BBGGRR); GDI+ wants 0xAARRGGBB.
    let to_argb = |c: u32| argb(cref(c));
    let bg = pal.background;
    let hdc = CreateCompatibleDC(hdc_out);
    let bmp = CreateCompatibleBitmap(hdc_out, width, height);
    let old_bmp = SelectObject(hdc, bmp as _);
    let off = |r: &RECT| rect(r.left, r.top - st.scroll, r.right, r.bottom - st.scroll);
    {
        let gr = G::new(hdc);
        gr.fill_rect(to_argb(bg), &rect(0, 0, width, height));
        if st.logo.right > st.logo.left {
            if let Some((img, _, _)) = logo(a.dark) {
                let l = off(&st.logo);
                GdipSetInterpolationMode(gr.g, InterpolationModeHighQualityBicubic);
                GdipDrawImageRectI(gr.g, img, l.left, l.top, l.right - l.left, l.bottom - l.top);
            }
        }
        for (p, r) in &st.items {
            let r = off(r);
            let hot = st.hot == Some(*p);
            match *p {
                Part::Row(i) => {
                    let selected = st.sel == Some(i);
                    let row_hot = st.hot.and_then(row_of) == Some(i);
                    if selected {
                        gr.fill_round(col.press, &r, 5.0 * k, false);
                    }
                    if row_hot {
                        gr.fill_round(col.hover, &r, 5.0 * k, false);
                    }
                }
                Part::Shut(i) | Part::Delete(i) => {
                    let show_it = st.hot.and_then(row_of) == Some(i) || st.sel == Some(i);
                    if !show_it {
                        continue;
                    }
                    if hot {
                        gr.fill_round(col.hover, &r, 4.0 * k, false);
                    }
                    let c = to_argb(pal.text);
                    if matches!(p, Part::Shut(_)) {
                        chrome::caption_glyph(&gr, chrome::Hit::TabClose(0), &r, c, false, k);
                    } else {
                        bin(&gr, &r, c, k);
                    }
                }
                Part::ShutHeading => {
                    if hot {
                        gr.fill_round(col.hover, &r, 4.0 * k, false);
                    }
                }
                Part::NewNote | Part::OpenFolder => {
                    if hot {
                        gr.fill_round(col.hover, &r, 4.0 * k, false);
                    }
                    if *p == Part::NewNote {
                        let sz = 16.0 * k;
                        chrome::draw_icon(
                            &gr,
                            Action::NewTab,
                            r.left as f32 + 10.0 * k,
                            (r.top + r.bottom) as f32 / 2.0 - sz / 2.0,
                            sz,
                            to_argb(pal.text),
                        );
                    }
                }
            }
        }
    }
    SetBkMode(hdc, TRANSPARENT as i32);
    let font = w.ui.chrome.font;
    let small = w.ui.chrome.small_font;
    let old_font = SelectObject(hdc, font as _);
    let draw = |text: &str, r: &RECT, color: u32, flags: u32| {
        SetTextColor(hdc, color);
        let mut t = wide(text);
        let mut rr = *r;
        DrawTextW(
            hdc,
            t.as_mut_ptr(),
            (t.len() - 1) as i32,
            &mut rr,
            flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
    };
    let subtle = cref(col.subtle);
    let first_left = st
        .items
        .iter()
        .find(|(p, _)| matches!(p, Part::Row(_)))
        .map(|(_, r)| r.left)
        .unwrap_or_else(|| (width - s(760).min(width - s(48))) / 2);
    let shut_head = st
        .items
        .iter()
        .find(|(p, _)| *p == Part::ShutHeading)
        .map(|(_, r)| r.top + s(4));
    for (text, top) in &st.heads {
        let is_shut = shut_head == Some(*top);
        let indent = if is_shut { s(32) } else { s(10) };
        let r = rect(first_left + indent, top - st.scroll, width, top + s(24) - st.scroll);
        SelectObject(hdc, small as _);
        draw(text, &r, subtle, DT_LEFT);
        if is_shut {
            // The same small arrow as beside headings in the editor: right when the
            // list is hidden, down when it shows.
            disclosure(hdc, first_left + s(18), top - st.scroll + s(12), s(6) / 2, st.shut_shown, subtle);
        }
    }
    for (p, r) in &st.items {
        let r = off(r);
        match *p {
            Part::Row(i) => {
                let row = &st.rows[i];
                SelectObject(hdc, small as _);
                let when = human_time(row.modified);
                let when_w = chrome::text_width(hwnd, small, &when) + s(12);
                let tr = rect(r.right - s(40) - when_w, r.top, r.right - s(40), r.bottom);
                draw(&when, &tr, subtle, DT_RIGHT);
                SelectObject(hdc, font as _);
                let label = nihil_core::session::tab_label(&row.name);
                let name_r = rect(r.left + s(10), r.top, tr.left - s(8), r.bottom);
                let color = if row.open { pal.text } else { cref(col.subtle) };
                draw(&label, &name_r, color, DT_LEFT | DT_END_ELLIPSIS);
                if !row.belongs.is_empty() {
                    let nw = chrome::text_width(hwnd, font, &label);
                    SelectObject(hdc, small as _);
                    let br = rect(name_r.left + nw + s(12), r.top, name_r.right, r.bottom);
                    if br.right - br.left > s(40) {
                        draw(&row.belongs, &br, subtle, DT_LEFT | DT_PATH_ELLIPSIS);
                    }
                    SelectObject(hdc, font as _);
                }
            }
            Part::NewNote => {
                let mut tr = r;
                tr.left += s(30);
                draw("New note", &tr, pal.text, DT_LEFT);
            }
            Part::OpenFolder => draw("Open folder", &r, pal.text, DT_CENTER),
            _ => {}
        }
    }
    SelectObject(hdc, old_font);
    BitBlt(hdc_out, 0, 0, width, height, hdc, 0, 0, SRCCOPY);
    SelectObject(hdc, old_bmp);
    DeleteObject(bmp as _);
    DeleteDC(hdc);
}

/// A small filled triangle centred on (cx, cy).
unsafe fn disclosure(hdc: HDC, cx: i32, cy: i32, u: i32, open: bool, color: u32) {
    let u = u.max(2);
    let pts = if open {
        [
            POINT { x: cx - u, y: cy - u / 2 },
            POINT { x: cx + u, y: cy - u / 2 },
            POINT { x: cx, y: cy + u / 2 + 1 },
        ]
    } else {
        [
            POINT { x: cx - u / 2, y: cy - u },
            POINT { x: cx - u / 2, y: cy + u },
            POINT { x: cx + u / 2 + 1, y: cy },
        ]
    };
    let brush = CreateSolidBrush(color);
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_brush = SelectObject(hdc, brush as _);
    let old_pen = SelectObject(hdc, pen as _);
    Polygon(hdc, pts.as_ptr(), 3);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    DeleteObject(brush as _);
    DeleteObject(pen as _);
}

/// A waste bin, in line with the other icons.
unsafe fn bin(gr: &G, r: &RECT, color: u32, k: f32) {
    let size = 16.0 * k;
    let g = chrome::Grid {
        ox: (r.left + r.right) as f32 / 2.0 - size / 2.0,
        oy: (r.top + r.bottom) as f32 / 2.0 - size / 2.0,
        k: size / 20.0,
    };
    let pen = gr.pen(color, (1.35 * g.k).max(1.0));
    pen.line(&g, 3.5, 5.5, 16.5, 5.5);
    pen.poly(&g, &[(8.0, 5.5), (8.0, 3.0), (12.0, 3.0), (12.0, 5.5)], false);
    pen.poly(&g, &[(5.0, 5.5), (6.0, 17.0), (14.0, 17.0), (15.0, 5.5)], false);
    pen.line(&g, 8.5, 8.5, 8.75, 14.0);
    pen.line(&g, 11.5, 8.5, 11.25, 14.0);
}

/// Something chosen on the page, by mouse or key.
pub fn run(wi: usize, act: Action) {
    let a = app();
    if wi >= a.windows.len() {
        return;
    }
    let st = &a.windows[wi].ui.home_state;
    let sel = st
        .sel
        .and_then(|i| st.rows.get(i))
        .map(|r| (r.path.clone(), r.open, r.name.clone()));
    match act {
        Action::ManagerSwitch | Action::ManagerReopen => {
            // Brings an open note's tab forward, or reopens a shut one.
            if let Some((p, _, _)) = sel {
                a.open_path(wi, &p);
            }
        }
        Action::ManagerShut => {
            if let Some((p, true, _)) = sel {
                shut(wi, &p);
            }
        }
        Action::ManagerDelete => {
            if let Some((p, open, name)) = sel {
                delete(wi, &p, open, &name);
            }
        }
        Action::ManagerOpenFolder => shell_open(&a.session.root.display().to_string(), None),
        Action::ManagerClose => {
            if !a.windows[wi].tabs.is_empty() {
                let ti = a.windows[wi].active.min(a.windows[wi].tabs.len() - 1);
                a.activate(wi, ti);
            }
        }
        _ => {}
    }
    if wi < app().windows.len() {
        refresh(wi);
    }
}

fn shut(wi: usize, p: &std::path::Path) {
    let a = app();
    match a.find_tab_by_path(p) {
        Some((w, t)) => a.close_tab(w, t),
        // A file in open with no tab (put there in Explorer while nihil ran).
        None => {
            let _ = a.session.shut(p);
        }
    }
    let _ = wi;
}

fn delete(wi: usize, p: &std::path::Path, open: bool, name: &str) {
    let a = app();
    let hwnd = a.windows[wi].hwnd;
    if !dialogs::yes_no(
        hwnd,
        &format!("Delete {} for good? This cannot be undone.", nihil_core::session::tab_label(name)),
    ) {
        return;
    }
    if open {
        if let Some((w, t)) = a.find_tab_by_path(p) {
            a.discard_tab(w, t);
        }
    }
    if let Err(e) = std::fs::remove_file(p) {
        if p.exists() {
            dialogs::warn(hwnd, &format!("Could not delete {}:\n{e}", p.display()));
        }
    }
    let _ = std::fs::remove_file(nihil_core::session::temp_path(p));
    a.index.unsaved_originals.retain(|u| u.file != name || open);
    a.index.recently_shut.retain(|n| n != name || open);
    a.index_dirty = true;
}

fn click(wi: usize, p: Part) {
    match p {
        Part::Row(i) => {
            app().windows[wi].ui.home_state.sel = Some(i);
            run(wi, Action::ManagerSwitch);
        }
        Part::Shut(i) => {
            app().windows[wi].ui.home_state.sel = Some(i);
            run(wi, Action::ManagerShut);
        }
        Part::Delete(i) => {
            app().windows[wi].ui.home_state.sel = Some(i);
            run(wi, Action::ManagerDelete);
        }
        Part::NewNote => app().run(wi, Action::NewTab),
        Part::OpenFolder => run(wi, Action::ManagerOpenFolder),
        Part::ShutHeading => {
            let st = &mut app().windows[wi].ui.home_state;
            st.shut_shown = !st.shut_shown;
            lay_out(wi);
            unsafe { InvalidateRect(app().windows[wi].ui.home, std::ptr::null(), 0) };
        }
    }
}

fn set_hot(wi: usize, p: Option<Part>) {
    let w = &mut app().windows[wi];
    if w.ui.home_state.hot != p {
        w.ui.home_state.hot = p;
        unsafe { InvalidateRect(w.ui.home, std::ptr::null(), 0) };
    }
}

fn move_sel(wi: usize, delta: i32) {
    let w = &mut app().windows[wi];
    let st = &mut w.ui.home_state;
    // Only the notes on show: shut ones only while their list is open.
    let shown = if st.shut_shown {
        st.rows.len()
    } else {
        st.rows.iter().filter(|r| r.open).count()
    };
    if shown == 0 {
        return;
    }
    let n = shown as i32;
    let next = match st.sel {
        None => {
            if delta > 0 {
                0
            } else {
                n - 1
            }
        }
        Some(i) => (i as i32 + delta).clamp(0, n - 1),
    } as usize;
    st.sel = Some(next);
    // Keep the selection in view.
    let hwnd = w.ui.home;
    let h = client_rect(hwnd).bottom;
    if let Some((_, r)) = st.items.iter().find(|(p, _)| *p == Part::Row(next)) {
        if r.top - st.scroll < 0 {
            st.scroll = r.top - scale(hwnd, 48);
        } else if r.bottom - st.scroll > h {
            st.scroll = r.bottom - h + scale(hwnd, 12);
        }
        st.scroll = st.scroll.clamp(0, (st.content_h - h).max(0));
    }
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(wi) = win_of(hwnd) else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    let xy = || ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(wi, hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_SIZE => {
            lay_out(wi);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let st = &mut app().windows[wi].ui.home_state;
            if !st.tracking {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                st.tracking = true;
            }
            let (x, y) = xy();
            set_hot(wi, part_at(wi, x, y));
            0
        }
        WM_MOUSELEAVE => {
            app().windows[wi].ui.home_state.tracking = false;
            set_hot(wi, None);
            0
        }
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = xy();
            if let Some(p) = part_at(wi, x, y) {
                click(wi, p);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
            let st = &mut app().windows[wi].ui.home_state;
            let h = client_rect(hwnd).bottom;
            st.scroll = (st.scroll - delta * scale(hwnd, 108) / 120)
                .clamp(0, (st.content_h - h).max(0));
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_KEYDOWN => {
            match wp as u16 {
                VK_DOWN => move_sel(wi, 1),
                VK_UP => move_sel(wi, -1),
                VK_HOME => move_sel(wi, -100_000),
                VK_END => move_sel(wi, 100_000),
                VK_NEXT => move_sel(wi, 10),
                VK_PRIOR => move_sel(wi, -10),
                _ => return DefWindowProcW(hwnd, msg, wp, lp),
            }
            0
        }
        WM_GETDLGCODE => DLGC_WANTARROWS as isize,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
