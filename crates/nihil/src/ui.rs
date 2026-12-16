//! The main window: tab bar, formatting toolbar, find bar, editor area and status bar.

use crate::app::{app, FindMode};
use crate::chrome::{self, Chrome, Hit};
use crate::win::*;
use nihil_core::actions::Action;
use nihil_core::index::WindowState;
use nihil_core::menus::Entry;
use nihil_core::settings::Binding;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const MAIN_CLASS: &str = "nihil.Main";
const TIMER_TICK: usize = 1;

// Control ids.
const ID_FIND_EDIT: usize = 300;
const ID_REPLACE_EDIT: usize = 301;
const ID_CASE: usize = 302;
const ID_WORD: usize = 303;
const ID_WRAP: usize = 304;
const ID_REGEX: usize = 305;
const ID_PREV: usize = 306;
const ID_NEXT: usize = 307;
const ID_REPLACE: usize = 308;
const ID_REPLACE_ALL: usize = 309;
const ID_ALL_TABS: usize = 310;
const ID_FIND_CLOSE: usize = 311;
const ID_RESULTS: usize = 312;
/// Menu ids: actions from 1000, styles from 3000.
const MENU_ACTION: usize = 1000;
const MENU_STYLE: usize = 3000;


pub struct Controls {
    pub chrome: Chrome,
    pub find_label: HWND,
    pub find_edit: HWND,
    pub replace_label: HWND,
    pub replace_edit: HWND,
    pub checks: [HWND; 4],
    pub buttons: Vec<(HWND, usize)>,
    pub match_label: HWND,
    pub results: HWND,
    /// Kept for the window's lifetime; its controls use them.
    #[allow(dead_code)]
    pub font: HFONT,
    #[allow(dead_code)]
    pub bold_font: HFONT,
    /// Backgrounds for the find bar's labels and boxes, matching the theme.
    pub bar_brush: HBRUSH,
    pub edit_brush: HBRUSH,
    /// The flat find-bar button under the mouse.
    pub hover_btn: HWND,
}

fn scale(hwnd: HWND, px: i32) -> i32 {
    (px as f32 * dpi_scale(hwnd)).round() as i32
}

pub fn register_classes() {
    unsafe {
        let class = wide(MAIN_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance(),
            hIcon: LoadIconW(instance(), 1 as _),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: LoadIconW(instance(), 1 as _),
        };
        RegisterClassExW(&wc);
    }
    crate::manager::register_class();
}

pub fn create_window(state: Option<&WindowState>) -> (HWND, Controls) {
    let class = wide(MAIN_CLASS);
    let title = wide("nihil");
    let (x, y, w, h) = match state {
        Some(s) if s.width > 200 && s.height > 150 && on_screen(s) => (s.x, s.y, s.width, s.height),
        _ => (CW_USEDEFAULT, CW_USEDEFAULT, 900, 680),
    };
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance(),
            std::ptr::null(),
        )
    };
    let font = ui_font(hwnd);
    let bold_font = unsafe {
        let mut lf: LOGFONTW = std::mem::zeroed();
        GetObjectW(
            font as _,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut lf as *mut _ as _,
        );
        lf.lfWeight = 700;
        CreateFontIndirectW(&lf)
    };
    let mk = |class: &str, text: &str, style: u32, id: usize| {
        let h = child(hwnd, class, text, style, 0, id);
        set_font(h, font);
        h
    };
    let find_label = mk("STATIC", "Find", SS_CENTERIMAGE, 0);
    let edit_style =
        (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_TABSTOP | WS_BORDER;
    let find_edit = mk("EDIT", "", edit_style, ID_FIND_EDIT);
    let replace_label = mk("STATIC", "Replace", SS_CENTERIMAGE, 0);
    let replace_edit = mk("EDIT", "", edit_style, ID_REPLACE_EDIT);
    unsafe {
        SetWindowSubclass(find_edit, Some(find_edit_proc), 2, 0);
        SetWindowSubclass(replace_edit, Some(find_edit_proc), 3, 0);
    }
    let check = |t: &str, id| mk("BUTTON", t, BS_AUTOCHECKBOX as u32 | WS_TABSTOP, id);
    let checks = [
        check("Match case", ID_CASE),
        check("Whole word", ID_WORD),
        check("Wrap around", ID_WRAP),
        check("Regex", ID_REGEX),
    ];
    let btn = |t: &str, id| {
        let h = mk("BUTTON", t, BS_OWNERDRAW as u32 | WS_TABSTOP, id);
        unsafe { SetWindowSubclass(h, Some(flat_button_proc), 5, 0) };
        (h, id)
    };
    let buttons = vec![
        btn("Previous", ID_PREV),
        btn("Next", ID_NEXT),
        btn("Replace", ID_REPLACE),
        btn("Replace all", ID_REPLACE_ALL),
        btn("All tabs", ID_ALL_TABS),
        btn("Close", ID_FIND_CLOSE),
    ];
    let match_label = mk("STATIC", "", SS_CENTERIMAGE | SS_ENDELLIPSIS, 0);
    let results = mk(
        "LISTBOX",
        "",
        (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL | WS_BORDER,
        ID_RESULTS,
    );
    unsafe { SetWindowSubclass(results, Some(results_proc), 4, 0) };
    let (cfont, small_font) = chrome::make_fonts(hwnd);
    let chrome = Chrome {
        tip: chrome::create_tips(hwnd),
        font: cfont,
        small_font,
        active: true,
        ..Default::default()
    };
    let c = Controls {
        chrome,
        find_label,
        find_edit,
        replace_label,
        replace_edit,
        checks,
        buttons,
        match_label,
        results,
        font,
        bold_font,
        bar_brush: std::ptr::null_mut(),
        edit_brush: std::ptr::null_mut(),
        hover_btn: std::ptr::null_mut(),
    };
    unsafe {
        // Drop the Windows title bar: the tab strip takes its place (see WM_NCCALCSIZE).
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        DragAcceptFiles(hwnd, 1);
        SetTimer(hwnd, TIMER_TICK, 250, None);
    }
    (hwnd, c)
}

fn on_screen(s: &WindowState) -> bool {
    let r = RECT {
        left: s.x,
        top: s.y,
        right: s.x + s.width,
        bottom: s.y + s.height,
    };
    unsafe { !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() }
}

/// Shows a window after it has its first tab, so it never flashes empty.
pub fn show_window(hwnd: HWND, s: &WindowState) {
    let wi = app().win_index(hwnd);
    if let Some(wi) = wi {
        rebuild_menu(wi);
        apply_theme(wi);
        sync_find_checks(wi);
    }
    unsafe {
        ShowWindow(
            hwnd,
            if s.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            },
        );
        UpdateWindow(hwnd);
    }
    if let Some(wi) = wi {
        layout(wi);
        let a = app();
        if let Some(ed) = a.active_editor(wi) {
            unsafe { SetFocus(ed.hwnd) };
        }
    }
}

pub fn bring_to_front(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

pub fn placement(hwnd: HWND) -> WindowState {
    let mut wp: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
    unsafe { GetWindowPlacement(hwnd, &mut wp) };
    let r = wp.rcNormalPosition;
    WindowState {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
        maximized: wp.showCmd == SW_SHOWMAXIMIZED as u32,
        ..Default::default()
    }
}

pub fn system_uses_dark() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut _ as _,
            &mut size,
        )
    };
    r == 0 && data == 0
}

pub fn apply_theme(wi: usize) {
    let a = app();
    let hwnd = a.windows[wi].hwnd;
    let dark: i32 = a.dark as i32;
    // DWMWA_USE_IMMERSIVE_DARK_MODE
    unsafe { DwmSetWindowAttribute(hwnd, 20, &dark as *const _ as _, 4) };
    set_menu_theme(a.dark);
    let col = chrome::colors();
    let ui = &mut a.windows[wi].ui;
    unsafe {
        for b in [ui.bar_brush, ui.edit_brush] {
            if !b.is_null() {
                DeleteObject(b as _);
            }
        }
        ui.bar_brush = CreateSolidBrush(chrome::cref(col.bar));
        ui.edit_brush = CreateSolidBrush(chrome::cref(0x1F1F1F));
        InvalidateRect(hwnd, std::ptr::null(), 1);
        for (h, _) in &ui.buttons {
            InvalidateRect(*h, std::ptr::null(), 1);
        }
    }
}

/// Popup menus follow the theme. Windows only offers this through uxtheme's unnamed
/// SetPreferredAppMode (ordinal 135) and FlushMenuThemes (136); missing ones are skipped.
fn set_menu_theme(dark: bool) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        let lib = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if lib.is_null() {
            return;
        }
        if let Some(f) = GetProcAddress(lib, 135 as _) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if dark { 2 } else { 3 });
        }
        if let Some(f) = GetProcAddress(lib, 136 as _) {
            let f: unsafe extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

// ---- layout --------------------------------------------------------------------------------------

pub fn layout(wi: usize) {
    let a = app();
    let Some(w) = a.windows.get(wi) else { return };
    let hwnd = w.hwnd;
    let r = client_rect(hwnd);
    let (width, height) = (r.right, r.bottom);
    let s = |px| scale(hwnd, px);
    let (top, status_top) = chrome::layout(wi, width, height);
    let a = app();
    let w = &a.windows[wi];
    let c = &w.ui;
    let mut y = top;
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };

    // Find bar.
    let fv = w.find_visible;
    let goto = w.find_mode == FindMode::GoTo;
    let replace = w.find_mode == FindMode::Replace;
    let row = s(26);
    let label_w = s(56);
    for h in [c.find_label, c.find_edit, c.match_label] {
        show(h, fv);
    }
    for h in c.checks {
        show(h, fv && !goto);
    }
    for (h, id) in &c.buttons {
        let visible = fv
            && match *id {
                ID_REPLACE | ID_REPLACE_ALL => replace,
                ID_FIND_CLOSE => true,
                _ => !goto,
            };
        show(*h, visible);
    }
    show(c.replace_label, fv && replace);
    show(c.replace_edit, fv && replace);
    if fv {
        set_text(c.find_label, if goto { "Line" } else { "Find" });
        let edit_w = (width / 3).max(s(160));
        move_window(c.find_label, s(4), y, label_w, row);
        move_window(c.find_edit, s(4) + label_w, y + s(1), edit_w, row - s(2));
        let mut bx = s(8) + label_w + edit_w;
        for (h, id) in &c.buttons {
            if matches!(*id, ID_PREV | ID_NEXT | ID_ALL_TABS) {
                let bw = if *id == ID_ALL_TABS { s(64) } else { s(28) };
                move_window(*h, bx, y, bw, row);
                bx += bw + s(2);
            }
        }
        move_window(c.match_label, bx + s(6), y, s(150), row);
        for (h, id) in &c.buttons {
            if *id == ID_FIND_CLOSE {
                move_window(*h, width - s(30), y, s(26), row);
            }
        }
        y += row + s(2);
        if !goto {
            let mut cx = s(4) + label_w;
            for (h, wdt) in c.checks.iter().zip([90, 95, 95, 65]) {
                move_window(*h, cx, y, s(wdt), row - s(4));
                cx += s(wdt);
            }
            y += row;
        }
        if replace {
            move_window(c.replace_label, s(4), y, label_w, row);
            move_window(c.replace_edit, s(4) + label_w, y + s(1), edit_w, row - s(2));
            let mut bx = s(8) + label_w + edit_w;
            for (h, id) in &c.buttons {
                if matches!(*id, ID_REPLACE | ID_REPLACE_ALL) {
                    let bw = s(80);
                    move_window(*h, bx, y, bw, row);
                    bx += bw + s(2);
                }
            }
            y += row + s(2);
        }
    }

    let mut bottom = status_top;

    // Find-in-all-tabs results.
    show(c.results, w.results_visible);
    if w.results_visible {
        let rh = s(140);
        move_window(c.results, 0, bottom - rh, width, rh);
        bottom -= rh;
    }

    // The active editor.
    if let Some(t) = w.tabs.get(w.active) {
        if let Some(ed) = t.editor {
            move_window(ed.hwnd, 0, y, width, bottom - y);
            ed.set_left_gutter(s(18));
        }
    }
}

// ---- tabs ------------------------------------------------------------------------------------------

pub fn refresh_tabs(wi: usize) {
    let a = app();
    let w = &a.windows[wi];
    if let Some(t) = w.tabs.get(w.active) {
        set_text(w.hwnd, &format!("{} - nihil", t.label()));
    }
    layout(wi);
}

// ---- menus ------------------------------------------------------------------------------------------

/// Settings changed: menus are built when opened, so only the layout needs redoing.
pub fn rebuild_menu(wi: usize) {
    layout(wi);
}

fn is_checked(wi: usize, act: Action) -> bool {
    let a = app();
    let t = a.windows[wi].tabs.get(a.windows[wi].active);
    let f = a.index.find;
    match act {
        Action::ToggleWordWrap => t.is_some_and(|t| t.word_wrap),
        Action::ToggleToolbar => a.settings.toolbar.visible,
        Action::ToggleStatusBar => a.settings.status_bar.visible,
        Action::ToggleMatchCase => f.match_case,
        Action::ToggleWholeWord => f.whole_word,
        Action::ToggleWrapAround => f.wrap_around,
        Action::ToggleRegex => f.regex,
        Action::ToggleMarkdownView => t.is_some_and(|t| t.view == crate::render::View::Formatted),
        _ => false,
    }
}

fn append_entries(wi: usize, menu: HMENU, entries: &[Entry]) {
    let a = app();
    unsafe {
        for e in entries {
            match e {
                Entry::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                Entry::Action(act) => {
                    let label = match a.keymap.label(Binding::Action(*act)) {
                        Some(k) => format!("{}\t{}", act.label(), k),
                        None => act.label().to_string(),
                    };
                    let l = wide(&label);
                    let flags = if is_checked(wi, *act) { MF_CHECKED } else { 0 };
                    AppendMenuW(
                        menu,
                        MF_STRING | flags,
                        MENU_ACTION + *act as usize,
                        l.as_ptr(),
                    );
                }
                Entry::Styles => {
                    let styles = CreatePopupMenu();
                    for (i, st) in a.settings.styles.iter().enumerate() {
                        let label = match a.keymap.label(Binding::Style(i)) {
                            Some(k) => format!("{}\t{}", st.name, k),
                            None => st.name.clone(),
                        };
                        let l = wide(&label);
                        AppendMenuW(styles, MF_STRING, MENU_STYLE + i, l.as_ptr());
                    }
                    let n = wide("Styles");
                    AppendMenuW(menu, MF_POPUP, styles as usize, n.as_ptr());
                }
            }
        }
    }
}

/// The entries of every dropdown, as the settings file gives them.
fn dropdowns() -> Vec<Vec<Entry>> {
    app()
        .settings
        .menus
        .iter()
        .map(|m| nihil_core::menus::parse_items(&m.items).unwrap_or_default())
        .collect()
}

/// Opens a dropdown or the settings menu under its button and runs the choice.
pub fn open_menu(wi: usize, which: Hit) {
    let Some(r) = chrome::rect_of(wi, which) else {
        return;
    };
    let hwnd = app().windows[wi].hwnd;
    let menu = unsafe { CreatePopupMenu() };
    let downs = dropdowns();
    match which {
        Hit::Menu(i) => {
            if let Some(entries) = downs.get(i) {
                append_entries(wi, menu, entries);
            }
        }
        _ => {
            // The settings menu: its own group first, then every other group as a submenu.
            for (name, entries) in nihil_core::menus::settings_menu(&downs) {
                if name == "Settings" {
                    append_entries(wi, menu, &entries);
                    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
                } else {
                    let sub = unsafe { CreatePopupMenu() };
                    append_entries(wi, sub, &entries);
                    let n = wide(name);
                    unsafe { AppendMenuW(menu, MF_POPUP, sub as usize, n.as_ptr()) };
                }
            }
        }
    }
    let right = which == Hit::Settings;
    let mut pt = POINT {
        x: if right { r.right } else { r.left },
        y: r.bottom + scale(hwnd, 2),
    };
    app().windows[wi].ui.chrome.pressed = Some(which);
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
        ClientToScreen(hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_TOPALIGN | if right { TPM_RIGHTALIGN } else { TPM_LEFTALIGN },
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        if let Some(w) = app().windows.get_mut(wi) {
            w.ui.chrome.pressed = None;
            w.ui.chrome.hot = None;
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        if cmd > 0 {
            on_command(wi, cmd as usize, 0, std::ptr::null_mut());
            if let Some(ed) = app().active_editor(wi) {
                SetFocus(ed.hwnd);
            }
        }
    }
}

pub fn styles_popup(wi: usize) {
    let a = app();
    let hwnd = a.windows[wi].hwnd;
    unsafe {
        let m = CreatePopupMenu();
        for (i, st) in a.settings.styles.iter().enumerate() {
            let l = wide(&st.name);
            AppendMenuW(m, MF_STRING, MENU_STYLE + i, l.as_ptr());
        }
        // Under the styles button if the toolbar has one, else at the left of the bar.
        let tool = a.windows[wi]
            .ui
            .chrome
            .tools
            .iter()
            .position(|t| *t == Action::StylesMenu);
        let r = tool
            .and_then(|i| chrome::rect_of(wi, Hit::Tool(i)))
            .unwrap_or(RECT {
                left: scale(hwnd, 8),
                top: 0,
                right: 0,
                bottom: a.windows[wi].ui.chrome.title_h + a.windows[wi].ui.chrome.bar_h,
            });
        let mut pt = POINT {
            x: r.left,
            y: r.bottom + scale(hwnd, 2),
        };
        ClientToScreen(hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(m);
        if cmd as usize >= MENU_STYLE {
            app().run_binding(wi, Binding::Style(cmd as usize - MENU_STYLE));
        }
    }
}

// ---- status bar ---------------------------------------------------------------------------------------

pub fn set_status_parts(wi: usize, parts: &[String]) {
    let w = &mut app().windows[wi];
    if w.ui.chrome.status_parts != parts {
        w.ui.chrome.status_parts = parts.to_vec();
        let c = &w.ui.chrome;
        let r = client_rect(w.hwnd);
        let sr = RECT {
            left: 0,
            top: c.status_top,
            right: r.right,
            bottom: r.bottom,
        };
        unsafe { InvalidateRect(w.hwnd, &sr, 0) };
    }
}

// ---- find bar ------------------------------------------------------------------------------------------

pub fn show_find(wi: usize, mode: FindMode) {
    let a = app();
    let w = &mut a.windows[wi];
    w.find_visible = true;
    w.find_mode = mode;
    let edit = w.ui.find_edit;
    // Start from the selection, as Notepad does.
    if mode != FindMode::GoTo {
        if let Some(ed) = a.active_editor(wi) {
            let (s, e) = ed.selection();
            if s != e && e - s < 200 {
                let text = ed.text();
                let pos = crate::richedit::Positions::new(&text);
                let sel = &text[pos.byte(s)..pos.byte(e)];
                if !sel.contains('\n') {
                    set_text(edit, sel);
                }
            }
        }
    } else {
        set_text(edit, "");
    }
    set_match_label(wi, "");
    layout(wi);
    unsafe {
        SetFocus(edit);
    }
    send(edit, 0x00B1 /* EM_SETSEL */, 0, -1);
    a.update_match_count(wi);
}

pub fn hide_find(wi: usize) {
    let a = app();
    let w = &mut a.windows[wi];
    w.find_visible = false;
    w.results_visible = false;
    layout(wi);
    if let Some(ed) = a.active_editor(wi) {
        unsafe { SetFocus(ed.hwnd) };
    }
}

pub fn set_match_label(wi: usize, s: &str) {
    set_text(app().windows[wi].ui.match_label, s);
}

pub fn sync_find_checks(wi: usize) {
    let a = app();
    let f = a.index.find;
    let c = &a.windows[wi].ui.checks;
    for (h, on) in c
        .iter()
        .zip([f.match_case, f.whole_word, f.wrap_around, f.regex])
    {
        send(*h, BM_SETCHECK, on as usize, 0);
    }
}

pub fn show_results(wi: usize, lines: &[String]) {
    let a = app();
    let w = &mut a.windows[wi];
    let lb = w.ui.results;
    send(lb, LB_RESETCONTENT, 0, 0);
    for l in lines {
        let s = wide(l);
        send(lb, LB_ADDSTRING, 0, s.as_ptr() as isize);
    }
    w.results_visible = true;
    layout(wi);
}

unsafe extern "system" fn find_edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    let parent = GetParent(hwnd);
    let Some(wi) = app().win_index(parent) else {
        return DefSubclassProc(hwnd, msg, wp, lp);
    };
    match msg {
        WM_KEYDOWN => match wp as u16 {
            VK_RETURN if !key_down(VK_SHIFT) => {
                let a = app();
                if id == 3 {
                    a.replace_one(wi);
                } else {
                    a.find_next(wi, true);
                }
                return 0;
            }
            VK_ESCAPE => {
                hide_find(wi);
                return 0;
            }
            VK_TAB => {
                let c = &app().windows[wi].ui;
                let next =
                    if hwnd == c.find_edit && app().windows[wi].find_mode == FindMode::Replace {
                        c.replace_edit
                    } else {
                        c.find_edit
                    };
                SetFocus(next);
                return 0;
            }
            _ => {}
        },
        WM_CHAR => {
            // Enter finds; Shift+Enter types a real line break (README section 8).
            if wp == 0x0D && !key_down(VK_SHIFT) {
                return 0;
            }
            if wp == 0x09 || wp == 0x1B {
                return 0;
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

unsafe extern "system" fn results_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN && wp as u16 == VK_RETURN {
        if let Some(wi) = app().win_index(GetParent(hwnd)) {
            let i = send(hwnd, LB_GETCURSEL, 0, 0);
            if i >= 0 {
                app().go_to_result(wi, i as usize);
            }
        }
        return 0;
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

// ---- the editor ----------------------------------------------------------------------------------------

pub fn subclass_editor(hwnd: HWND) {
    unsafe { SetWindowSubclass(hwnd, Some(editor_proc), 10, 0) };
}

unsafe extern "system" fn editor_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let gutter = scale(hwnd, 18);
    match msg {
        // Pasting always inserts plain text (README section 6).
        WM_PASTE => {
            send(hwnd, crate::richedit::EM_PASTESPECIAL, 13, 0);
            return 0;
        }
        WM_CHAR if wp == 0x09 && !key_down(VK_CONTROL) => {
            if app().settings.editor.tab_inserts_spaces {
                let n = app().settings.editor.tab_width.max(1) as usize;
                let s = wide(&" ".repeat(n));
                send(hwnd, crate::richedit::EM_REPLACESEL, 1, s.as_ptr() as isize);
                return 0;
            }
        }
        WM_LBUTTONDOWN => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            if let Some((wi, ti)) = app().find_editor(hwnd) {
                let ed = app().windows[wi].tabs[ti].editor.unwrap();
                if x < gutter {
                    let cp = ed.char_from_pos(gutter + 2, y);
                    app().toggle_fold_at_line(wi, ti, cp);
                    return 0;
                }
                if key_down(VK_CONTROL) {
                    let cp = ed.char_from_pos(x, y);
                    if app().open_link_at(wi, ti, cp) {
                        return 0;
                    }
                }
            }
        }
        WM_PAINT => {
            let r = DefSubclassProc(hwnd, msg, wp, lp);
            paint_gutter(hwnd, gutter);
            return r;
        }
        WM_SIZE => {
            let r = DefSubclassProc(hwnd, msg, wp, lp);
            if let Some((_, _)) = app().find_editor(hwnd) {
                crate::richedit::Editor::from_hwnd(hwnd).set_left_gutter(gutter);
            }
            return r;
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// Draws the fold arrows beside headings (README 7.4).
unsafe fn paint_gutter(hwnd: HWND, gutter: i32) {
    let Some((wi, ti)) = app().find_editor(hwnd) else {
        return;
    };
    let marks = app().heading_marks(wi, ti);
    if marks.is_empty() {
        return;
    }
    let ed = app().windows[wi].tabs[ti].editor.unwrap();
    let r = client_rect(hwnd);
    let hdc = GetDC(hwnd);
    let color = app().palette.mark;
    let brush = CreateSolidBrush(color);
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_brush = SelectObject(hdc, brush as _);
    let old_pen = SelectObject(hdc, pen as _);
    let u = (scale(hwnd, 9) / 2).max(3);
    for (cp, folded) in marks {
        let (_, y) = ed.pos_from_char(cp);
        if y < r.top - 40 || y > r.bottom {
            continue;
        }
        // A small triangle: pointing right when folded, down when open.
        let cx = gutter / 2;
        let cy = y + scale(hwnd, 9);
        let pts = if folded {
            [
                POINT {
                    x: cx - u / 2,
                    y: cy - u,
                },
                POINT {
                    x: cx - u / 2,
                    y: cy + u,
                },
                POINT {
                    x: cx + u / 2 + 1,
                    y: cy,
                },
            ]
        } else {
            [
                POINT {
                    x: cx - u,
                    y: cy - u / 2,
                },
                POINT {
                    x: cx + u,
                    y: cy - u / 2,
                },
                POINT {
                    x: cx,
                    y: cy + u / 2 + 1,
                },
            ]
        };
        Polygon(hdc, pts.as_ptr(), 3);
    }
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    DeleteObject(brush as _);
    DeleteObject(pen as _);
    ReleaseDC(hwnd, hdc);
}

// ---- the window procedure ---------------------------------------------------------------------------------

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !crate::app::started() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let Some(wi) = app().win_index(hwnd) else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    match msg {
        WM_SIZE => {
            layout(wi);
            0
        }
        // No Windows title bar: keep the resize borders but give the top to the tab strip.
        WM_NCCALCSIZE if wp != 0 => {
            let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
            let top = p.rgrc[0].top;
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            p.rgrc[0].top = top;
            if chrome::is_maximized(hwnd) {
                // A maximised window hangs its frame off-screen; keep the tabs on it.
                p.rgrc[0].top += chrome::frame_thickness(hwnd);
            }
            r
        }
        WM_NCHITTEST => {
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            if r != HTCLIENT as isize {
                return r;
            }
            let mut pt = POINT {
                x: (lp & 0xFFFF) as i16 as i32,
                y: ((lp >> 16) & 0xFFFF) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            chrome::nc_hit_test(wi, hwnd, pt.x, pt.y) as isize
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            chrome::paint(wi, hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            chrome::track_leave(hwnd, wi);
            let h = chrome::hit(wi, x, y);
            if let Some(from) = app().windows[wi].ui.chrome.drag_from {
                if let Some(Hit::Tab(to) | Hit::TabClose(to)) = h {
                    if to != from {
                        app().move_tab(wi, from, to);
                        app().windows[wi].ui.chrome.drag_from = Some(to);
                    }
                }
            }
            chrome::set_hot(wi, h);
            0
        }
        WM_MOUSELEAVE => {
            app().windows[wi].ui.chrome.tracking = false;
            chrome::set_hot(wi, None);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy(lp);
            match chrome::hit(wi, x, y) {
                Some(Hit::Tab(i)) => {
                    app().activate(wi, i);
                    app().windows[wi].ui.chrome.drag_from = Some(i);
                    SetCapture(hwnd);
                }
                Some(h @ (Hit::Menu(_) | Hit::Settings)) => open_menu(wi, h),
                Some(h) => {
                    let tool = match h {
                        Hit::Tool(i) => app().windows[wi].ui.chrome.tools.get(i).copied(),
                        _ => None,
                    };
                    if tool == Some(Action::StylesMenu) {
                        app().windows[wi].ui.chrome.pressed = Some(h);
                        styles_popup(wi);
                        app().windows[wi].ui.chrome.pressed = None;
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    } else {
                        app().windows[wi].ui.chrome.pressed = Some(h);
                        SetCapture(hwnd);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                None => {}
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lp);
            let pressed = app().windows[wi].ui.chrome.pressed.take();
            app().windows[wi].ui.chrome.drag_from = None;
            ReleaseCapture();
            InvalidateRect(hwnd, std::ptr::null(), 0);
            if let Some(h) = pressed {
                if chrome::hit(wi, x, y) == Some(h) {
                    chrome_click(wi, h);
                }
            }
            0
        }
        WM_MBUTTONUP => {
            let (x, y) = xy(lp);
            if let Some(Hit::Tab(i) | Hit::TabClose(i)) = chrome::hit(wi, x, y) {
                // Middle click closes a tab, as in Notepad.
                app().close_tab(wi, i);
            }
            0
        }
        WM_CAPTURECHANGED => {
            if let Some(w) = app().windows.get_mut(wi) {
                w.ui.chrome.drag_from = None;
                if w.ui.chrome.pressed.take().is_some() {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        // Alt plus a menu's first letter opens it, as a menu bar would.
        WM_SYSCOMMAND if (wp & 0xFFF0) == SC_KEYMENU as usize && lp > 0 && lp != 0x20 => {
            let ch = char::from_u32(lp as u32).map(|c| c.to_ascii_lowercase());
            let found = app().settings.menus.iter().position(|m| {
                m.name.chars().next().map(|c| c.to_ascii_lowercase()) == ch
            });
            match found {
                Some(i) => open_menu(wi, Hit::Menu(i)),
                None => open_menu(wi, Hit::Settings),
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wp as HDC;
            let col = chrome::colors();
            SetTextColor(hdc, chrome::cref(col.text));
            SetBkColor(hdc, chrome::cref(col.bar));
            app().windows[wi].ui.bar_brush as LRESULT
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX if app().dark => {
            let hdc = wp as HDC;
            SetTextColor(hdc, chrome::cref(0xFFFFFF));
            SetBkColor(hdc, chrome::cref(0x1F1F1F));
            app().windows[wi].ui.edit_brush as LRESULT
        }
        WM_DRAWITEM => {
            draw_flat_button(wi, &*(lp as *const DRAWITEMSTRUCT));
            1
        }
        WM_ACTIVATE => {
            app().windows[wi].ui.chrome.active = (wp & 0xFFFF) != 0;
            InvalidateRect(hwnd, std::ptr::null(), 0);
            if (wp & 0xFFFF) != 0 {
                app().last_window = app().windows[wi].id;
                if let Some(ed) = app().active_editor(wi) {
                    SetFocus(ed.hwnd);
                }
            }
            0
        }
        WM_ACTIVATEAPP => {
            if wp != 0 {
                app().check_disk();
            }
            0
        }
        WM_TIMER => {
            if wp == TIMER_TICK && wi == 0 {
                app().tick();
            }
            0
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            let code = (wp >> 16) & 0xFFFF;
            let ctl = lp as HWND;
            on_command(wi, id, code as u32, ctl);
            0
        }
        WM_NOTIFY => {
            let hdr = &*(lp as *const NMHDR);
            let a = app();
            if hdr.code == TTN_GETDISPINFOW {
                chrome::on_tip_text(wi, lp);
            } else if hdr.code == crate::richedit::EN_SELCHANGE {
                if let Some((w2, t2)) = a.find_editor(hdr.hwndFrom) {
                    a.on_selection_change(w2, t2);
                }
            }
            0
        }
        WM_DROPFILES => {
            let hdrop = wp as HDROP;
            let n = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
            let mut paths = Vec::new();
            for i in 0..n {
                let mut buf = vec![0u16; 1024];
                DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                paths.push(path_from_wide(&buf));
            }
            DragFinish(hdrop);
            app().open_paths(wi, &paths);
            0
        }
        WM_COPYDATA => {
            crate::on_copy_data(lp);
            1
        }
        WM_SETTINGCHANGE => {
            if lp == 0 {
                return 0;
            }
            let what = from_pwstr(lp as *const u16);
            if what == "ImmersiveColorSet" && app().settings.theme.mode == "system" {
                app().apply_settings_everywhere();
            }
            0
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            0
        }
        // Windows is shutting down or restarting: write everything now (README 5.2).
        WM_QUERYENDSESSION => {
            let a = app();
            a.write_everything_now();
            a.save_index();
            1
        }
        WM_ENDSESSION => 0,
        WM_CLOSE => {
            app().close_window(wi);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn on_command(wi: usize, id: usize, code: u32, ctl: HWND) {
    let a = app();
    if ctl.is_null() {
        // Menu.
        if (MENU_STYLE..MENU_STYLE + 1000).contains(&id) {
            a.run_binding(wi, Binding::Style(id - MENU_STYLE));
        } else if id >= MENU_ACTION {
            if let Some(act) = Action::ALL
                .iter()
                .find(|x| **x as usize == id - MENU_ACTION)
            {
                a.run(wi, *act);
            }
        }
        return;
    }
    // A RichEdit change notification.
    if code == crate::richedit::EN_CHANGE {
        if let Some((w2, t2)) = a.find_editor(ctl) {
            a.on_change(w2, t2);
            return;
        }
    }
    match id {
        ID_FIND_EDIT if code == EN_CHANGE as u32 => a.update_match_count(wi),
        ID_CASE | ID_WORD | ID_WRAP | ID_REGEX if code == BN_CLICKED => {
            let on = send(ctl, BM_GETCHECK, 0, 0) == 1;
            match id {
                ID_CASE => a.index.find.match_case = on,
                ID_WORD => a.index.find.whole_word = on,
                ID_WRAP => a.index.find.wrap_around = on,
                _ => a.index.find.regex = on,
            }
            a.index_dirty = true;
            a.update_match_count(wi);
        }
        ID_PREV => a.find_next(wi, false),
        ID_NEXT => a.find_next(wi, true),
        ID_REPLACE => a.replace_one(wi),
        ID_REPLACE_ALL => a.replace_all(wi),
        ID_ALL_TABS => a.find_in_all_tabs(wi),
        ID_FIND_CLOSE => hide_find(wi),
        ID_RESULTS if code == LBN_DBLCLK as u32 => {
            let i = send(ctl, LB_GETCURSEL, 0, 0);
            if i >= 0 {
                a.go_to_result(wi, i as usize);
            }
        }
        _ => {}
    }
}

fn xy(lp: LPARAM) -> (i32, i32) {
    (
        (lp & 0xFFFF) as i16 as i32,
        ((lp >> 16) & 0xFFFF) as i16 as i32,
    )
}

/// A click on something in the chrome, released over the same thing.
fn chrome_click(wi: usize, h: Hit) {
    let a = app();
    let hwnd = a.windows[wi].hwnd;
    let refocus = |wi: usize| {
        if let Some(ed) = app().active_editor(wi) {
            unsafe { SetFocus(ed.hwnd) };
        }
    };
    unsafe {
        match h {
            Hit::TabClose(i) => a.close_tab(wi, i),
            Hit::NewTab => a.run(wi, Action::NewTab),
            Hit::Minimize => {
                ShowWindow(hwnd, SW_MINIMIZE);
            }
            Hit::Maximize => {
                ShowWindow(
                    hwnd,
                    if chrome::is_maximized(hwnd) {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            }
            Hit::Close => {
                PostMessageW(hwnd, WM_SYSCOMMAND, SC_CLOSE as usize, 0);
            }
            Hit::Tool(i) => {
                if let Some(act) = a.windows[wi].ui.chrome.tools.get(i).copied() {
                    a.run(wi, act);
                    refocus(wi);
                }
            }
            Hit::Session => a.run(wi, Action::SessionManager),
            Hit::Status(i) => {
                if let Some(act) = chrome::status_action(i) {
                    a.run(wi, act);
                }
            }
            Hit::Tab(_) | Hit::Menu(_) | Hit::Settings => {}
        }
    }
}

/// The find bar's buttons: flat, shaded while hovered or pressed.
fn draw_flat_button(wi: usize, d: &DRAWITEMSTRUCT) {
    let a = app();
    let col = chrome::colors();
    let hdc = d.hDC;
    let r = d.rcItem;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let hot = a.windows[wi].ui.hover_btn == d.hwndItem;
    let id = d.CtlID as usize;
    unsafe {
        let bg = CreateSolidBrush(chrome::cref(col.bar));
        FillRect(hdc, &r, bg);
        DeleteObject(bg as _);
        if hot || pressed {
            let c = if app().dark {
                if pressed { 0x4A4A4A } else { 0x3A3A3A }
            } else if pressed {
                0xE0E0E0
            } else {
                0xEBEBEB
            };
            let b = CreateSolidBrush(chrome::cref(c));
            let pen = CreatePen(PS_SOLID, 1, chrome::cref(c));
            let ob = SelectObject(hdc, b as _);
            let op = SelectObject(hdc, pen as _);
            let rad = scale(d.hwndItem, 8);
            RoundRect(hdc, r.left, r.top, r.right, r.bottom, rad, rad);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(b as _);
            DeleteObject(pen as _);
        }
        let pen = CreatePen(PS_SOLID, scale(d.hwndItem, 1).max(1), chrome::cref(col.text));
        let op = SelectObject(hdc, pen as _);
        let cx = (r.left + r.right) / 2;
        let cy = (r.top + r.bottom) / 2;
        let u = scale(d.hwndItem, 4);
        let line = |x1: i32, y1: i32, x2: i32, y2: i32| {
            MoveToEx(hdc, x1, y1, std::ptr::null_mut());
            LineTo(hdc, x2, y2);
        };
        match id {
            ID_PREV => {
                line(cx - u, cy + u / 2, cx, cy - u / 2);
                line(cx, cy - u / 2, cx + u + 1, cy + u / 2 + 1);
            }
            ID_NEXT => {
                line(cx - u, cy - u / 2, cx, cy + u / 2);
                line(cx, cy + u / 2, cx + u + 1, cy - u / 2 - 1);
            }
            ID_FIND_CLOSE => {
                line(cx - u, cy - u, cx + u + 1, cy + u + 1);
                line(cx + u, cy - u, cx - u - 1, cy + u + 1);
            }
            _ => {
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, chrome::cref(col.text));
                let mut t = wide(&get_text(d.hwndItem));
                let mut rr = r;
                DrawTextW(
                    hdc,
                    t.as_mut_ptr(),
                    (t.len() - 1) as i32,
                    &mut rr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }
        SelectObject(hdc, op);
        DeleteObject(pen as _);
    }
}

unsafe extern "system" fn flat_button_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let parent = GetParent(hwnd);
    if let Some(wi) = app().win_index(parent) {
        match msg {
            WM_MOUSEMOVE => {
                if app().windows[wi].ui.hover_btn != hwnd {
                    let old = app().windows[wi].ui.hover_btn;
                    app().windows[wi].ui.hover_btn = hwnd;
                    if !old.is_null() {
                        InvalidateRect(old, std::ptr::null(), 0);
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut t);
                }
            }
            WM_MOUSELEAVE => {
                if app().windows[wi].ui.hover_btn == hwnd {
                    app().windows[wi].ui.hover_btn = std::ptr::null_mut();
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            _ => {}
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
