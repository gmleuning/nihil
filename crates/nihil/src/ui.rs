//! The main window: tab bar, formatting toolbar, find bar, editor area and status bar.

use crate::app::{app, FindMode};
use crate::win::*;
use nihil_core::actions::Action;
use nihil_core::index::WindowState;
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
const ID_TABS: usize = 100;
const ID_NEW: usize = 101;
const ID_SESSION: usize = 102;
const ID_STATUS: usize = 103;
const ID_TOOL_FIRST: usize = 200;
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

const TOOLBAR: &[(&str, Option<Action>)] = &[
    ("Styles", Some(Action::StylesMenu)),
    ("B", Some(Action::Bold)),
    ("I", Some(Action::Italic)),
    ("\u{2022} List", Some(Action::BulletedList)),
    ("1. List", Some(Action::NumberedList)),
    ("Link", Some(Action::InsertLink)),
    ("Clear", Some(Action::ClearFormatting)),
];

pub struct Controls {
    pub tabs: HWND,
    pub new_btn: HWND,
    pub session_btn: HWND,
    pub toolbar: Vec<HWND>,
    pub status: HWND,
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
    pub menu: HMENU,
    pub drag_from: Option<usize>,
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
    let tabs = mk(
        "SysTabControl32",
        "",
        TCS_FOCUSNEVER | WS_CLIPSIBLINGS | TCS_TOOLTIPS,
        ID_TABS,
    );
    unsafe { SetWindowSubclass(tabs, Some(tabs_proc), 1, 0) };
    let new_btn = mk("BUTTON", "+", BS_PUSHBUTTON as u32, ID_NEW);
    let session_btn = mk("BUTTON", "Session", BS_PUSHBUTTON as u32, ID_SESSION);
    let toolbar: Vec<HWND> = TOOLBAR
        .iter()
        .enumerate()
        .map(|(i, (t, _))| {
            mk(
                "BUTTON",
                t,
                BS_PUSHBUTTON as u32 | BS_FLAT as u32,
                ID_TOOL_FIRST + i,
            )
        })
        .collect();
    set_font(toolbar[1], bold_font);
    let status = mk("msctls_statusbar32", "", SBARS_SIZEGRIP, ID_STATUS);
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
    let btn = |t: &str, id| (mk("BUTTON", t, BS_PUSHBUTTON as u32 | WS_TABSTOP, id), id);
    let buttons = vec![
        btn("\u{2191}", ID_PREV),
        btn("\u{2193}", ID_NEXT),
        btn("Replace", ID_REPLACE),
        btn("Replace all", ID_REPLACE_ALL),
        btn("All tabs", ID_ALL_TABS),
        btn("\u{00D7}", ID_FIND_CLOSE),
    ];
    let match_label = mk("STATIC", "", SS_CENTERIMAGE | SS_ENDELLIPSIS, 0);
    let results = mk(
        "LISTBOX",
        "",
        (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL | WS_BORDER,
        ID_RESULTS,
    );
    unsafe { SetWindowSubclass(results, Some(results_proc), 4, 0) };
    let c = Controls {
        tabs,
        new_btn,
        session_btn,
        toolbar,
        status,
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
        menu: std::ptr::null_mut(),
        drag_from: None,
    };
    unsafe {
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
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
}

// ---- layout --------------------------------------------------------------------------------------

pub fn layout(wi: usize) {
    let a = app();
    let Some(w) = a.windows.get(wi) else { return };
    let hwnd = w.hwnd;
    let c = &w.ui;
    let r = client_rect(hwnd);
    let (width, height) = (r.right, r.bottom);
    let s = |px| scale(hwnd, px);
    let mut y = 0;

    // Tab bar with its two buttons.
    // Only the row of tabs is shown, not the tab control's empty page below it.
    let mut ir = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let row_h = if send(c.tabs, TCM_GETITEMRECT, 0, &mut ir as *mut _ as isize) != 0 {
        ir.bottom + s(1)
    } else {
        s(24)
    };
    let tab_h = row_h.max(s(22));
    let btn_w = s(30);
    let session_w = s(70);
    move_window(c.tabs, 0, y + s(2), width - btn_w - session_w - s(8), tab_h);
    move_window(
        c.new_btn,
        width - btn_w - session_w - s(6),
        y + s(3),
        btn_w,
        tab_h - s(4),
    );
    move_window(
        c.session_btn,
        width - session_w - s(2),
        y + s(3),
        session_w,
        tab_h - s(4),
    );
    y += tab_h + s(4);

    // Formatting toolbar.
    let show_tb = a.settings.toolbar.visible;
    let mut x = s(4);
    for (i, b) in c.toolbar.iter().enumerate() {
        show(*b, show_tb);
        let bw = s(if i == 0 {
            70
        } else if i <= 2 {
            28
        } else {
            56
        });
        move_window(*b, x, y, bw, s(24));
        x += bw + s(2);
    }
    if show_tb {
        y += s(28);
    }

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

    // Status bar.
    let mut bottom = height;
    let sb = a.settings.status_bar.visible;
    show(c.status, sb);
    if sb {
        send(c.status, WM_SIZE, 0, 0);
        let mut sr = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe { GetWindowRect(c.status, &mut sr) };
        bottom -= sr.bottom - sr.top;
        let widths = [s(120), s(240), s(330), s(380), s(500), s(620), -1];
        let mut parts = widths;
        let n = parts.len();
        // Let the message part take what is left.
        parts[n - 1] = -1;
        send(c.status, SB_SETPARTS, n, parts.as_ptr() as isize);
    }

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
    let tabs = w.ui.tabs;
    send(tabs, TCM_DELETEALLITEMS, 0, 0);
    for (i, t) in w.tabs.iter().enumerate() {
        let mut label = wide(&t.label());
        let item = TCITEMW {
            mask: TCIF_TEXT,
            dwState: 0,
            dwStateMask: 0,
            pszText: label.as_mut_ptr(),
            cchTextMax: 0,
            iImage: -1,
            lParam: 0,
        };
        send(tabs, TCM_INSERTITEMW, i, &item as *const _ as isize);
    }
    send(tabs, TCM_SETCURSEL, w.active, 0);
    if let Some(t) = w.tabs.get(w.active) {
        set_text(w.hwnd, &format!("{} - nihil", t.label()));
    }
}

unsafe extern "system" fn tabs_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let hit = |lp: LPARAM| {
        let mut ht = TCHITTESTINFO {
            pt: POINT {
                x: (lp & 0xFFFF) as i16 as i32,
                y: ((lp >> 16) & 0xFFFF) as i16 as i32,
            },
            flags: 0,
        };
        send(hwnd, TCM_HITTEST, 0, &mut ht as *mut _ as isize)
    };
    let parent = GetParent(hwnd);
    match msg {
        WM_LBUTTONDOWN => {
            let i = hit(lp);
            if let Some(wi) = app().win_index(parent) {
                if i >= 0 {
                    app().windows[wi].ui.drag_from = Some(i as usize);
                    SetCapture(hwnd);
                    app().activate(wi, i as usize);
                }
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            if let Some(wi) = app().win_index(parent) {
                if let Some(from) = app().windows[wi].ui.drag_from {
                    let i = hit(lp);
                    if i >= 0 && i as usize != from {
                        app().move_tab(wi, from, i as usize);
                        app().windows[wi].ui.drag_from = Some(i as usize);
                    }
                }
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(wi) = app().win_index(parent) {
                app().windows[wi].ui.drag_from = None;
            }
            if msg == WM_LBUTTONUP {
                ReleaseCapture();
            }
        }
        WM_MBUTTONUP => {
            // Middle click closes a tab, as in Notepad.
            let i = hit(lp);
            if let (Some(wi), true) = (app().win_index(parent), i >= 0) {
                app().close_tab(wi, i as usize);
            }
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

// ---- menus ------------------------------------------------------------------------------------------

pub fn rebuild_menu(wi: usize) {
    let a = app();
    let w = &mut a.windows[wi];
    unsafe {
        let old = w.ui.menu;
        let bar = CreateMenu();
        let item = |menu: HMENU, act: Action| {
            let label = match a.keymap.label(Binding::Action(act)) {
                Some(k) => format!("{}\t{}", act.label(), k),
                None => act.label().to_string(),
            };
            let l = wide(&label);
            AppendMenuW(menu, MF_STRING, MENU_ACTION + act as usize, l.as_ptr());
        };
        let sep = |menu: HMENU| {
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        };
        let sub = |name: &str, f: &dyn Fn(HMENU)| {
            let m = CreatePopupMenu();
            f(m);
            let n = wide(name);
            AppendMenuW(bar, MF_POPUP, m as usize, n.as_ptr());
        };
        use Action::*;
        sub("&File", &|m| {
            for x in [NewTab, NewWindow, Open, Save, SaveAs, SaveAll] {
                item(m, x);
            }
            sep(m);
            for x in [SessionManager, ReopenClosedTab, OpenSessionFolder] {
                item(m, x);
            }
            sep(m);
            for x in [CloseTab, CloseWindow, Exit] {
                item(m, x);
            }
        });
        sub("&Edit", &|m| {
            for x in [Undo, Redo] {
                item(m, x);
            }
            sep(m);
            for x in [Cut, Copy, Paste, SelectAll] {
                item(m, x);
            }
            sep(m);
            for x in [
                Find,
                FindNext,
                FindPrevious,
                Replace,
                ReplaceAll,
                FindInAllTabs,
                GoToLine,
            ] {
                item(m, x);
            }
            let opts = CreatePopupMenu();
            for x in [
                ToggleMatchCase,
                ToggleWholeWord,
                ToggleWrapAround,
                ToggleRegex,
            ] {
                item(opts, x);
            }
            let n = wide("Find options");
            AppendMenuW(m, MF_POPUP, opts as usize, n.as_ptr());
        });
        sub("F&ormat", &|m| {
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
            AppendMenuW(m, MF_POPUP, styles as usize, n.as_ptr());
            for x in [
                Bold,
                Italic,
                BulletedList,
                NumberedList,
                InsertLink,
                ClearFormatting,
            ] {
                item(m, x);
            }
            sep(m);
            for x in [FoldSection, UnfoldSection, FoldAll, UnfoldAll] {
                item(m, x);
            }
        });
        sub("&View", &|m| {
            for x in [
                ToggleMarkdownView,
                ToggleWordWrap,
                ToggleToolbar,
                ToggleStatusBar,
                CycleCount,
            ] {
                item(m, x);
            }
            sep(m);
            for x in [ZoomIn, ZoomOut, ZoomReset] {
                item(m, x);
            }
            sep(m);
            for x in [
                NextTab,
                PreviousTab,
                MoveTabLeft,
                MoveTabRight,
                MoveTabToNewWindow,
            ] {
                item(m, x);
            }
            sep(m);
            for x in [CycleEncoding, CycleLineEnding] {
                item(m, x);
            }
        });
        sub("&Settings", &|m| {
            for x in [OpenSettings, WriteDefaultSettings] {
                item(m, x);
            }
            sep(m);
            for x in [RegisterWithWindows, OpenDefaultApps] {
                item(m, x);
            }
        });
        SetMenu(w.hwnd, bar);
        w.ui.menu = bar;
        if !old.is_null() {
            DestroyMenu(old);
        }
    }
}

fn check_menu(menu: HMENU, act: Action, on: bool) {
    unsafe {
        CheckMenuItem(
            menu,
            (MENU_ACTION + act as usize) as u32,
            if on { MF_CHECKED } else { MF_UNCHECKED },
        )
    };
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
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        GetWindowRect(a.windows[wi].ui.toolbar[0], &mut r);
        let cmd = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
            r.left,
            r.bottom,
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
    let a = app();
    let sb = a.windows[wi].ui.status;
    for (i, p) in parts.iter().enumerate() {
        let w = wide(p);
        send(sb, SB_SETTEXTW, i, w.as_ptr() as isize);
    }
}

fn status_click(wi: usize, x: i32) {
    let sb = app().windows[wi].ui.status;
    let mut edges = [0i32; 8];
    let n = send(sb, SB_GETPARTS, edges.len(), edges.as_mut_ptr() as isize) as usize;
    let part = edges[..n]
        .iter()
        .position(|e| *e < 0 || x < *e)
        .unwrap_or(n);
    let action = match part {
        1 => Some(Action::CycleCount),
        2 => Some(Action::ToggleMarkdownView),
        3 => Some(Action::ZoomReset),
        4 => Some(Action::CycleLineEnding),
        5 => Some(Action::CycleEncoding),
        _ => None,
    };
    if let Some(act) = action {
        app().run(wi, act);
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
        WM_ACTIVATE => {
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
            if hdr.hwndFrom == a.windows[wi].ui.tabs && hdr.code == TCN_SELCHANGE {
                let i = send(hdr.hwndFrom, TCM_GETCURSEL, 0, 0);
                if i >= 0 {
                    a.activate(wi, i as usize);
                }
            } else if hdr.hwndFrom == a.windows[wi].ui.status && hdr.code == NM_CLICK {
                let nm = &*(lp as *const NMMOUSE);
                status_click(wi, nm.pt.x);
            } else if hdr.code == crate::richedit::EN_SELCHANGE {
                if let Some((w2, t2)) = a.find_editor(hdr.hwndFrom) {
                    a.on_selection_change(w2, t2);
                }
            }
            0
        }
        WM_INITMENUPOPUP => {
            let a = app();
            let m = a.windows[wi].ui.menu;
            let t = a.windows[wi].tabs.get(a.windows[wi].active);
            let f = a.index.find;
            check_menu(m, Action::ToggleWordWrap, t.is_some_and(|t| t.word_wrap));
            check_menu(m, Action::ToggleToolbar, a.settings.toolbar.visible);
            check_menu(m, Action::ToggleStatusBar, a.settings.status_bar.visible);
            check_menu(m, Action::ToggleMatchCase, f.match_case);
            check_menu(m, Action::ToggleWholeWord, f.whole_word);
            check_menu(m, Action::ToggleWrapAround, f.wrap_around);
            check_menu(m, Action::ToggleRegex, f.regex);
            check_menu(
                m,
                Action::ToggleMarkdownView,
                t.is_some_and(|t| t.view == crate::render::View::Formatted),
            );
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
        ID_NEW if code == BN_CLICKED => a.run(wi, Action::NewTab),
        ID_SESSION if code == BN_CLICKED => a.run(wi, Action::SessionManager),
        i if (ID_TOOL_FIRST..ID_TOOL_FIRST + TOOLBAR.len()).contains(&i) && code == BN_CLICKED => {
            if let Some(act) = TOOLBAR[i - ID_TOOL_FIRST].1 {
                a.run(wi, act);
                if let Some(ed) = a.active_editor(wi) {
                    unsafe { SetFocus(ed.hwnd) };
                }
            }
        }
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
