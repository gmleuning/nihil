//! The settings page: the common settings as controls, and the dropdown menus and toolbar as
//! lists to move actions between. Every change is written straight into `settings.toml`
//! (keeping its comments) and applied, so the file and the page never disagree.

use crate::app::app;
use crate::chrome;
use crate::win::*;
use nihil_core::actions::Action;
use nihil_core::menus;
use nihil_core::settings::{MenuDef, Settings};
use nihil_core::settings_edit::{self, Value};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "nihil.Settings";
const PAGES: [&str; 4] = ["Appearance", "Editor", "Menus and toolbar", "Files and session"];

/// What a control changes.
#[derive(Clone, Copy, PartialEq)]
enum Field {
    ThemeMode,
    UiFont,
    UiSize,
    ShowToolbar,
    ShowStatus,
    StatusCount,
    Font,
    FontSize,
    LineHeight,
    CodeFont,
    CodeSize,
    WordWrap,
    TabWidth,
    TabSpaces,
    OpenIn,
    Encoding,
    LineEnding,
    Folder,
}

struct Control {
    hwnd: HWND,
    label: HWND,
    page: usize,
    field: Option<Field>,
}

#[derive(Default)]
struct State {
    hwnd: HWND,
    page: usize,
    hot_page: Option<usize>,
    controls: Vec<Control>,
    /// Menus and toolbar page.
    target: HWND,
    available: HWND,
    items: HWND,
    name_edit: HWND,
    buttons: Vec<(HWND, usize)>,
    note: HWND,
    font: HFONT,
    title_font: HFONT,
    fonts: Vec<String>,
    loading: bool,
    close_hot: bool,
}

static mut STATE: Option<State> = None;

#[allow(static_mut_refs)]
fn st() -> &'static mut State {
    unsafe { STATE.get_or_insert_with(State::default) }
}

const NAV_W: i32 = 190;

const ID_BASE: usize = 100;
const ID_TARGET: usize = 50;
const ID_AVAILABLE: usize = 51;
const ID_ITEMS: usize = 52;
const ID_NAME: usize = 53;
const B_ADD: usize = 60;
const B_REMOVE: usize = 61;
const B_UP: usize = 62;
const B_DOWN: usize = 63;
const B_NEW_MENU: usize = 64;
const B_RENAME: usize = 65;
const B_DELETE_MENU: usize = 66;
const B_FOLDER: usize = 67;
const B_FILE: usize = 68;
const B_REGISTER: usize = 69;
const B_DEFAULT_APPS: usize = 70;

pub fn register_class() {
    unsafe {
        let class = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance(),
            hIcon: LoadIconW(instance(), 1 as _),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: LoadIconW(instance(), 1 as _),
        };
        RegisterClassExW(&wc);
    }
}

fn scale(hwnd: HWND, px: i32) -> i32 {
    (px as f32 * dpi_scale(hwnd)).round() as i32
}

/// Lets Tab move between the page's controls and Escape close it.
pub fn pre_translate(msg: &MSG) -> bool {
    let s = st();
    if s.hwnd.is_null() {
        return false;
    }
    unsafe {
        let root = GetAncestor(msg.hwnd, GA_ROOT);
        if root != s.hwnd {
            return false;
        }
        if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_ESCAPE {
            DestroyWindow(s.hwnd);
            return true;
        }
        IsDialogMessageW(s.hwnd, msg) != 0
    }
}

pub fn open() {
    let s = st();
    if !s.hwnd.is_null() {
        crate::ui::bring_to_front(s.hwnd);
        return;
    }
    let a = app();
    let owner = a
        .target_window()
        .map(|i| a.windows[i].hwnd)
        .unwrap_or(std::ptr::null_mut());
    let class = wide(CLASS);
    let title = wide("Settings - nihil");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            640,
            owner,
            std::ptr::null_mut(),
            instance(),
            std::ptr::null(),
        )
    };
    let dark: i32 = a.dark as i32;
    unsafe {
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            20,
            &dark as *const _ as _,
            4,
        )
    };
    s.hwnd = hwnd;
    s.page = 0;
    s.controls.clear();
    s.buttons.clear();
    s.font = chrome::make_fonts(hwnd).0;
    s.title_font = unsafe {
        let mut lf: LOGFONTW = std::mem::zeroed();
        GetObjectW(
            s.font as _,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut lf as *mut _ as _,
        );
        lf.lfHeight = lf.lfHeight * 3 / 2;
        CreateFontIndirectW(&lf)
    };
    s.fonts = installed_fonts(hwnd);
    build_controls(hwnd);
    load_values();
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);
    }
    layout();
}

fn installed_fonts(hwnd: HWND) -> Vec<String> {
    unsafe extern "system" fn cb(
        lf: *const LOGFONTW,
        _tm: *const TEXTMETRICW,
        _t: u32,
        lp: LPARAM,
    ) -> i32 {
        let v = &mut *(lp as *mut Vec<String>);
        let name = from_wide(&(*lf).lfFaceName);
        if !name.starts_with('@') && !v.contains(&name) {
            v.push(name);
        }
        1
    }
    let mut v: Vec<String> = Vec::new();
    unsafe {
        let hdc = GetDC(hwnd);
        let mut lf: LOGFONTW = std::mem::zeroed();
        lf.lfCharSet = DEFAULT_CHARSET as u8;
        EnumFontFamiliesExW(hdc, &lf, Some(cb), &mut v as *mut _ as isize, 0);
        ReleaseDC(hwnd, hdc);
    }
    let builtin = nihil_core::settings::DEFAULT_FONT.to_string();
    if !v.contains(&builtin) {
        v.push(builtin);
    }
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn add(page: usize, label: &str, class: &str, style: u32, field: Option<Field>) -> HWND {
    let s = st();
    let id = ID_BASE + s.controls.len();
    let l = if label.is_empty() {
        std::ptr::null_mut()
    } else {
        let h = child(s.hwnd, "STATIC", label, SS_LEFT, 0, 0);
        set_font(h, s.font);
        h
    };
    let h = child(s.hwnd, class, "", style | WS_TABSTOP, 0, id);
    set_font(h, s.font);
    s.controls.push(Control {
        hwnd: h,
        label: l,
        page,
        field,
    });
    h
}

fn combo(page: usize, label: &str, field: Field, items: &[&str]) -> HWND {
    let h = add(
        page,
        label,
        "COMBOBOX",
        (CBS_DROPDOWNLIST | WS_VSCROLL as i32) as u32,
        Some(field),
    );
    for i in items {
        let w = wide(i);
        send(h, CB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    h
}

fn font_combo(page: usize, label: &str, field: Field) -> HWND {
    let h = add(
        page,
        label,
        "COMBOBOX",
        (CBS_DROPDOWN | CBS_AUTOHSCROLL | WS_VSCROLL as i32) as u32,
        Some(field),
    );
    for f in &st().fonts {
        let w = wide(f);
        send(h, CB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    h
}

fn number(page: usize, label: &str, field: Field) -> HWND {
    add(page, label, "EDIT", ES_AUTOHSCROLL as u32 | WS_BORDER, Some(field))
}

fn check(page: usize, text: &str, field: Field) -> HWND {
    let h = add(page, "", "BUTTON", BS_AUTOCHECKBOX as u32, Some(field));
    set_text(h, text);
    h
}

fn button(page: usize, text: &str, id: usize) -> HWND {
    let s = st();
    let h = child(s.hwnd, "BUTTON", text, BS_PUSHBUTTON as u32 | WS_TABSTOP, 0, id);
    set_font(h, s.font);
    s.buttons.push((h, id));
    s.controls.push(Control {
        hwnd: h,
        label: std::ptr::null_mut(),
        page,
        field: None,
    });
    h
}

fn build_controls(_hwnd: HWND) {
    // Appearance.
    combo(0, "Theme", Field::ThemeMode, &["Follow Windows", "Light", "Dark"]);
    font_combo(0, "Interface font", Field::UiFont);
    number(0, "Interface font size (points)", Field::UiSize);
    check(0, "Show the toolbar", Field::ShowToolbar);
    check(0, "Show the status bar", Field::ShowStatus);
    combo(0, "Status bar count", Field::StatusCount, &["Words", "Characters", "None"]);
    // Editor.
    font_combo(1, "Text font", Field::Font);
    number(1, "Text size (points)", Field::FontSize);
    number(1, "Line height (times the font's own)", Field::LineHeight);
    font_combo(1, "Code font", Field::CodeFont);
    number(1, "Code size (points)", Field::CodeSize);
    check(1, "Wrap long lines", Field::WordWrap);
    number(1, "Tab width (characters)", Field::TabWidth);
    check(1, "Tab key inserts spaces", Field::TabSpaces);
    // Files and session.
    add(
        3,
        "Session folder (used from the next start; notes are not moved)",
        "EDIT",
        (ES_AUTOHSCROLL | ES_READONLY) as u32 | WS_BORDER,
        Some(Field::Folder),
    );
    button(3, "Change…", B_FOLDER);
    combo(3, "Files opened from Explorer open in", Field::OpenIn, &["A new tab", "A new window"]);
    combo(
        3,
        "Encoding of new notes",
        Field::Encoding,
        &["UTF-8", "UTF-8 with BOM", "UTF-16 LE", "UTF-16 BE"],
    );
    combo(3, "Line endings of new notes", Field::LineEnding, &["Windows (CRLF)", "Unix (LF)"]);
    button(3, "Open the settings file", B_FILE);
    button(3, "Register with Windows", B_REGISTER);
    button(3, "Open Default apps", B_DEFAULT_APPS);

    // Menus and toolbar.
    let s = st();
    let mk = |class: &str, style: u32, id: usize| {
        let h = child(s.hwnd, class, "", style | WS_TABSTOP, 0, id);
        set_font(h, s.font);
        h
    };
    s.target = mk(
        "COMBOBOX",
        (CBS_DROPDOWNLIST | WS_VSCROLL as i32) as u32,
        ID_TARGET,
    );
    let list_style = (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL | WS_BORDER;
    s.available = mk("LISTBOX", list_style, ID_AVAILABLE);
    s.items = mk("LISTBOX", list_style, ID_ITEMS);
    s.name_edit = mk("EDIT", ES_AUTOHSCROLL as u32 | WS_BORDER, ID_NAME);
    s.note = child(s.hwnd, "STATIC", "", SS_LEFT, 0, 0);
    set_font(s.note, s.font);
    for (t, id) in [
        ("Add  >", B_ADD),
        ("<  Remove", B_REMOVE),
        ("Move up", B_UP),
        ("Move down", B_DOWN),
        ("New menu", B_NEW_MENU),
        ("Rename", B_RENAME),
        ("Delete menu", B_DELETE_MENU),
    ] {
        button(2, t, id);
    }
}

fn current_text() -> String {
    let a = app();
    std::fs::read_to_string(&a.settings_path).unwrap_or_else(|_| {
        nihil_core::settings::with_session_folder(
            &nihil_core::settings::default_settings_text(),
            &a.settings.session.folder,
        )
    })
}

/// Writes one change into the settings file and applies it.
fn write(edit: impl FnOnce(&str) -> Result<String, String>) {
    let a = app();
    let text = current_text();
    let out = match edit(&text) {
        Ok(t) => t,
        Err(e) => {
            crate::dialogs::warn(st().hwnd, &format!("Could not change the settings file:\n{e}"));
            return;
        }
    };
    if let Err(problems) = Settings::parse(&out) {
        let list: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
        crate::dialogs::warn(
            st().hwnd,
            &format!("That value isn't allowed, so nothing was changed.\n\n{}", list.join("\n")),
        );
        load_values();
        return;
    }
    if let Err(e) = nihil_core::session::atomic_write(&a.settings_path, out.as_bytes()) {
        crate::dialogs::warn(
            st().hwnd,
            &format!("Could not write {}:\n{e}", a.settings_path.display()),
        );
        return;
    }
    if let Some(wi) = a.target_window() {
        a.reload_settings(wi);
    }
}

fn set_value(table: &str, key: &str, v: Value) {
    write(|t| settings_edit::set(t, table, key, v));
}

fn combo_index(h: HWND) -> usize {
    send(h, CB_GETCURSEL, 0, 0).max(0) as usize
}

fn combo_text(h: HWND) -> String {
    let i = send(h, CB_GETCURSEL, 0, 0);
    if i >= 0 {
        let n = send(h, CB_GETLBTEXTLEN, i as usize, 0).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        send(h, CB_GETLBTEXT, i as usize, buf.as_mut_ptr() as isize);
        from_wide(&buf)
    } else {
        get_text(h)
    }
}

fn select(h: HWND, i: usize) {
    send(h, CB_SETCURSEL, i, 0);
}

fn select_text(h: HWND, text: &str) {
    let w = wide(text);
    let i = send(h, CB_FINDSTRINGEXACT, usize::MAX, w.as_ptr() as isize);
    if i >= 0 {
        send(h, CB_SETCURSEL, i as usize, 0);
    } else {
        set_text(h, text);
    }
}

fn fmt(n: f32) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Shows the current settings in the controls.
fn load_values() {
    let s = st();
    s.loading = true;
    let set = &app().settings;
    for c in &s.controls {
        let Some(f) = c.field else { continue };
        let h = c.hwnd;
        match f {
            Field::ThemeMode => select(
                h,
                match set.theme.mode.as_str() {
                    "light" => 1,
                    "dark" => 2,
                    _ => 0,
                },
            ),
            Field::UiFont => select_text(h, &set.interface.font),
            Field::UiSize => set_text(h, &fmt(set.interface.font_size)),
            Field::ShowToolbar => {
                send(h, BM_SETCHECK, set.toolbar.visible as usize, 0);
            }
            Field::ShowStatus => {
                send(h, BM_SETCHECK, set.status_bar.visible as usize, 0);
            }
            Field::StatusCount => select(
                h,
                match set.status_bar.count.as_str() {
                    "characters" => 1,
                    "none" => 2,
                    _ => 0,
                },
            ),
            Field::Font => select_text(h, &set.editor.font),
            Field::FontSize => set_text(h, &fmt(set.editor.font_size)),
            Field::LineHeight => set_text(h, &fmt(set.editor.line_height)),
            Field::CodeFont => select_text(h, &set.editor.code_font),
            Field::CodeSize => set_text(h, &fmt(set.editor.code_font_size)),
            Field::WordWrap => {
                send(h, BM_SETCHECK, set.editor.word_wrap as usize, 0);
            }
            Field::TabWidth => set_text(h, &set.editor.tab_width.to_string()),
            Field::TabSpaces => {
                send(h, BM_SETCHECK, set.editor.tab_inserts_spaces as usize, 0);
            }
            Field::OpenIn => select(h, (set.files.open_in == "window") as usize),
            Field::Encoding => select(
                h,
                match set.files.new_note_encoding.as_str() {
                    "utf-8-bom" => 1,
                    "utf-16-le" => 2,
                    "utf-16-be" => 3,
                    _ => 0,
                },
            ),
            Field::LineEnding => select(h, (set.files.new_note_line_ending == "lf") as usize),
            Field::Folder => set_text(h, &set.session.folder),
        }
    }
    load_targets();
    s.loading = false;
}

/// The menus and the toolbar, as the list at the top of the page shows them.
fn load_targets() {
    let s = st();
    let keep = send(s.target, CB_GETCURSEL, 0, 0);
    send(s.target, CB_RESETCONTENT, 0, 0);
    for m in &app().settings.menus {
        let w = wide(&format!("Menu: {}", m.name));
        send(s.target, CB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    let w = wide("Toolbar");
    send(s.target, CB_ADDSTRING, 0, w.as_ptr() as isize);
    let n = send(s.target, CB_GETCOUNT, 0, 0);
    let i = if keep >= 0 && keep < n { keep } else { 0 };
    send(s.target, CB_SETCURSEL, i as usize, 0);
    load_lists();
}

fn editing_toolbar() -> bool {
    combo_index(st().target) >= app().settings.menus.len()
}

/// The ids in the list being edited.
fn target_ids() -> Vec<String> {
    let set = &app().settings;
    let i = combo_index(st().target);
    match set.menus.get(i) {
        Some(m) => m.items.clone(),
        None => set.toolbar.buttons.clone(),
    }
}

fn label_of(id: &str) -> String {
    match id {
        "-" => "- - - separator - - -".into(),
        "|" => "- - - gap - - -".into(),
        menus::STYLES => "Styles (submenu)".into(),
        _ => Action::from_id(id)
            .map(|a| a.label().to_string())
            .unwrap_or_else(|| id.to_string()),
    }
}

/// The entries offered in the left list: every action not already in the list being edited.
fn available_ids() -> Vec<String> {
    let in_list = target_ids();
    let mut v = vec![if editing_toolbar() { "|".to_string() } else { "-".to_string() }];
    if !editing_toolbar() && !in_list.iter().any(|x| x == menus::STYLES) {
        v.push(menus::STYLES.into());
    }
    for a in Action::ALL {
        if menus::is_manager(*a) {
            continue;
        }
        if !in_list.iter().any(|x| x == a.id()) {
            v.push(a.id().to_string());
        }
    }
    v
}

fn fill_list(h: HWND, ids: &[String]) {
    send(h, LB_RESETCONTENT, 0, 0);
    for id in ids {
        let w = wide(&label_of(id));
        send(h, LB_ADDSTRING, 0, w.as_ptr() as isize);
    }
}

fn load_lists() {
    let s = st();
    fill_list(s.available, &available_ids());
    fill_list(s.items, &target_ids());
    let set = &app().settings;
    let i = combo_index(s.target);
    set_text(
        s.name_edit,
        set.menus.get(i).map(|m| m.name.as_str()).unwrap_or(""),
    );
    let note = if editing_toolbar() {
        "Buttons in the toolbar, left to right. Actions with no icon show their name."
    } else {
        "Items in this menu, top to bottom. Every action that is in no menu is in the settings menu (the gear)."
    };
    set_text(s.note, note);
    for (h, id) in &s.buttons {
        if matches!(*id, B_RENAME | B_DELETE_MENU) {
            unsafe { EnableWindow(*h, (!editing_toolbar()) as i32) };
        }
    }
}

fn save_target(ids: Vec<String>) {
    let set = &app().settings;
    let i = combo_index(st().target);
    if i < set.menus.len() {
        let mut m = set.menus.clone();
        m[i].items = ids;
        write(|t| settings_edit::set_menus(t, &m));
    } else {
        set_value("toolbar", "buttons", Value::List(ids));
    }
    load_targets();
}

fn on_list_button(id: usize) {
    let s = st();
    let mut ids = target_ids();
    let sel = send(s.items, LB_GETCURSEL, 0, 0);
    match id {
        B_ADD => {
            let a = send(s.available, LB_GETCURSEL, 0, 0);
            let avail = available_ids();
            if a < 0 {
                return;
            }
            let at = if sel >= 0 { sel as usize + 1 } else { ids.len() };
            ids.insert(at, avail[a as usize].clone());
            save_target(ids);
            send(s.items, LB_SETCURSEL, at, 0);
        }
        B_REMOVE if sel >= 0 => {
            ids.remove(sel as usize);
            save_target(ids);
            let n = send(s.items, LB_GETCOUNT, 0, 0);
            if n > 0 {
                send(s.items, LB_SETCURSEL, (sel.min(n - 1)) as usize, 0);
            }
        }
        B_UP if sel > 0 => {
            ids.swap(sel as usize, sel as usize - 1);
            save_target(ids);
            send(s.items, LB_SETCURSEL, sel as usize - 1, 0);
        }
        B_DOWN if sel >= 0 && (sel as usize) + 1 < ids.len() => {
            ids.swap(sel as usize, sel as usize + 1);
            save_target(ids);
            send(s.items, LB_SETCURSEL, sel as usize + 1, 0);
        }
        B_NEW_MENU => {
            let mut name = get_text(s.name_edit).trim().to_string();
            let mut m = app().settings.menus.clone();
            if name.is_empty() || m.iter().any(|x| x.name == name) {
                name = format!("Menu {}", m.len() + 1);
            }
            m.push(MenuDef {
                name,
                items: Vec::new(),
            });
            let n = m.len() - 1;
            write(|t| settings_edit::set_menus(t, &m));
            load_targets();
            send(s.target, CB_SETCURSEL, n, 0);
            load_lists();
        }
        B_RENAME => {
            let name = get_text(s.name_edit).trim().to_string();
            let i = combo_index(s.target);
            let mut m = app().settings.menus.clone();
            if name.is_empty() || i >= m.len() {
                return;
            }
            m[i].name = name;
            write(|t| settings_edit::set_menus(t, &m));
            load_targets();
        }
        B_DELETE_MENU => {
            let i = combo_index(s.target);
            let mut m = app().settings.menus.clone();
            if i < m.len() {
                m.remove(i);
                write(|t| settings_edit::set_menus(t, &m));
                send(s.target, CB_SETCURSEL, 0, 0);
                load_targets();
            }
        }
        _ => {}
    }
}

/// A control changed: write what it now says.
fn on_field(f: Field, h: HWND) {
    if st().loading {
        return;
    }
    let checked = || send(h, BM_GETCHECK, 0, 0) == 1;
    let num = || get_text(h).trim().replace(',', ".").parse::<f64>().ok();
    match f {
        Field::ThemeMode => set_value(
            "theme",
            "mode",
            Value::Str(["system", "light", "dark"][combo_index(h).min(2)].into()),
        ),
        Field::UiFont => set_value("interface", "font", Value::Str(combo_text(h))),
        Field::Font => set_value("editor", "font", Value::Str(combo_text(h))),
        Field::CodeFont => set_value("editor", "code_font", Value::Str(combo_text(h))),
        Field::UiSize | Field::FontSize | Field::LineHeight | Field::CodeSize | Field::TabWidth => {
            let Some(n) = num() else {
                load_values();
                return;
            };
            let (table, key) = match f {
                Field::UiSize => ("interface", "font_size"),
                Field::FontSize => ("editor", "font_size"),
                Field::LineHeight => ("editor", "line_height"),
                Field::CodeSize => ("editor", "code_font_size"),
                _ => ("editor", "tab_width"),
            };
            let v = if f == Field::TabWidth {
                Value::Int(n.round().max(1.0) as i64)
            } else {
                Value::Float(n)
            };
            set_value(table, key, v);
        }
        Field::ShowToolbar => set_value("toolbar", "visible", Value::Bool(checked())),
        Field::ShowStatus => set_value("status_bar", "visible", Value::Bool(checked())),
        Field::StatusCount => set_value(
            "status_bar",
            "count",
            Value::Str(["words", "characters", "none"][combo_index(h).min(2)].into()),
        ),
        Field::WordWrap => set_value("editor", "word_wrap", Value::Bool(checked())),
        Field::TabSpaces => set_value("editor", "tab_inserts_spaces", Value::Bool(checked())),
        Field::OpenIn => set_value(
            "files",
            "open_in",
            Value::Str(["tab", "window"][combo_index(h).min(1)].into()),
        ),
        Field::Encoding => set_value(
            "files",
            "new_note_encoding",
            Value::Str(["utf-8", "utf-8-bom", "utf-16-le", "utf-16-be"][combo_index(h).min(3)].into()),
        ),
        Field::LineEnding => set_value(
            "files",
            "new_note_line_ending",
            Value::Str(["crlf", "lf"][combo_index(h).min(1)].into()),
        ),
        Field::Folder => {}
    }
}

fn layout() {
    let s = st();
    if s.hwnd.is_null() {
        return;
    }
    let hwnd = s.hwnd;
    let sc = |px| scale(hwnd, px);
    let r = client_rect(hwnd);
    let left = sc(NAV_W) + sc(28);
    let width = (r.right - left - sc(28)).max(sc(200));
    let field_w = width.min(sc(420));
    let mut y = sc(76);
    let row = sc(28);
    for c in &s.controls {
        let visible = c.page == s.page;
        show(c.hwnd, visible);
        if !c.label.is_null() {
            show(c.label, visible);
        }
    }
    let on2 = s.page == 2;
    for h in [s.target, s.available, s.items, s.name_edit, s.note] {
        show(h, on2);
    }
    if on2 {
        move_window(s.target, left, y, sc(260), sc(300));
        y += row + sc(6);
        move_window(s.name_edit, left, y, sc(260), row - sc(2));
        let mut bx = left + sc(270);
        for (h, id) in &s.buttons {
            if matches!(*id, B_NEW_MENU | B_RENAME | B_DELETE_MENU) {
                move_window(*h, bx, y, sc(96), row - sc(2));
                bx += sc(100);
            }
        }
        y += row + sc(8);
        move_window(s.note, left, y, width, sc(36));
        y += sc(40);
        let list_h = (r.bottom - y - sc(24)).max(sc(120));
        let lw = (width - sc(120)) / 2;
        move_window(s.available, left, y, lw, list_h);
        let mid = left + lw + sc(10);
        let mut by = y;
        for (h, id) in &s.buttons {
            if matches!(*id, B_ADD | B_REMOVE | B_UP | B_DOWN) {
                move_window(*h, mid, by, sc(100), row);
                by += row + sc(6);
                if *id == B_REMOVE {
                    by += sc(16);
                }
            }
        }
        move_window(s.items, mid + sc(110), y, lw, list_h);
    } else {
        for c in s.controls.iter().filter(|c| c.page == s.page) {
            let is_check = c.label.is_null() && c.field.is_some();
            if !c.label.is_null() {
                move_window(c.label, left, y, width, sc(20));
                y += sc(22);
            }
            if c.field.is_none() {
                // A button.
                let is_folder = s
                    .buttons
                    .iter()
                    .any(|(h, id)| *h == c.hwnd && *id == B_FOLDER);
                if is_folder {
                    // Beside the folder box, which was just placed.
                    move_window(c.hwnd, left + field_w + sc(8), y - row - sc(12), sc(96), row);
                    continue;
                }
                move_window(c.hwnd, left, y, sc(200), row);
                y += row + sc(8);
                continue;
            }
            let h = if is_check { sc(24) } else { row };
            let w = if is_check { width } else { field_w };
            let ctl_h = if class_is_combo(c.hwnd) { sc(320) } else { h };
            move_window(c.hwnd, left, y, w, ctl_h);
            y += h + sc(12);
        }
    }
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
}

fn class_is_combo(h: HWND) -> bool {
    let mut buf = [0u16; 32];
    unsafe { GetClassNameW(h, buf.as_mut_ptr(), 32) };
    from_wide(&buf).eq_ignore_ascii_case("ComboBox")
}

fn nav_rect(i: usize) -> RECT {
    let hwnd = st().hwnd;
    let sc = |px| scale(hwnd, px);
    RECT {
        left: sc(10),
        top: sc(60) + i as i32 * sc(40),
        right: sc(NAV_W),
        bottom: sc(60) + i as i32 * sc(40) + sc(36),
    }
}

fn paint(hdc_out: HDC) {
    let s = st();
    let hwnd = s.hwnd;
    let col = chrome::colors();
    let r = client_rect(hwnd);
    let sc = |px| scale(hwnd, px);
    unsafe {
        let hdc = CreateCompatibleDC(hdc_out);
        let bmp = CreateCompatibleBitmap(hdc_out, r.right.max(1), r.bottom.max(1));
        let ob = SelectObject(hdc, bmp as _);
        let fill = |rc: &RECT, c: u32| {
            let b = CreateSolidBrush(chrome::cref(c));
            FillRect(hdc, rc, b);
            DeleteObject(b as _);
        };
        fill(&r, col.bar);
        let nav = RECT {
            left: 0,
            top: 0,
            right: sc(NAV_W) + sc(10),
            bottom: r.bottom,
        };
        fill(&nav, col.strip);
        SetBkMode(hdc, TRANSPARENT as i32);
        let of = SelectObject(hdc, s.title_font as _);
        SetTextColor(hdc, chrome::cref(col.text));
        let mut t = wide("Settings");
        let mut tr = RECT {
            left: sc(20),
            top: sc(14),
            right: sc(NAV_W),
            bottom: sc(50),
        };
        DrawTextW(hdc, t.as_mut_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        let mut t = wide(PAGES[s.page]);
        let mut tr = RECT {
            left: sc(NAV_W) + sc(28),
            top: sc(14),
            right: r.right,
            bottom: sc(50),
        };
        DrawTextW(hdc, t.as_mut_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        SelectObject(hdc, s.font as _);
        for (i, name) in PAGES.iter().enumerate() {
            let nr = nav_rect(i);
            if i == s.page || s.hot_page == Some(i) {
                let c = if i == s.page {
                    col.bar
                } else if app().dark {
                    0x2A2A2A
                } else {
                    0xE4E4E4
                };
                let b = CreateSolidBrush(chrome::cref(c));
                let p = CreatePen(PS_SOLID, 1, chrome::cref(c));
                let ob2 = SelectObject(hdc, b as _);
                let op = SelectObject(hdc, p as _);
                RoundRect(hdc, nr.left, nr.top, nr.right, nr.bottom, sc(8), sc(8));
                SelectObject(hdc, ob2);
                SelectObject(hdc, op);
                DeleteObject(b as _);
                DeleteObject(p as _);
            }
            if i == s.page {
                // A short accent bar, as Windows 11 marks the current page.
                let bar = RECT {
                    left: nr.left + sc(2),
                    top: nr.top + sc(10),
                    right: nr.left + sc(5),
                    bottom: nr.bottom - sc(10),
                };
                fill(&bar, 0xC42B1C);
            }
            let mut t = wide(name);
            let mut tr = nr;
            tr.left += sc(16);
            DrawTextW(hdc, t.as_mut_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        }
        // The close button.
        let cr = close_rect();
        if s.close_hot {
            fill(&cr, 0xC42B1C);
        }
        let glyph = if s.close_hot { 0xFFFFFF } else { col.text };
        let pen = CreatePen(PS_SOLID, sc(1).max(1), chrome::cref(glyph));
        let op = SelectObject(hdc, pen as _);
        let (cx, cy, u) = ((cr.left + cr.right) / 2, (cr.top + cr.bottom) / 2, sc(5));
        MoveToEx(hdc, cx - u, cy - u, std::ptr::null_mut());
        LineTo(hdc, cx + u + 1, cy + u + 1);
        MoveToEx(hdc, cx + u, cy - u, std::ptr::null_mut());
        LineTo(hdc, cx - u - 1, cy + u + 1);
        SelectObject(hdc, op);
        DeleteObject(pen as _);
        SelectObject(hdc, of);
        BitBlt(hdc_out, 0, 0, r.right, r.bottom, hdc, 0, 0, SRCCOPY);
        SelectObject(hdc, ob);
        DeleteObject(bmp as _);
        DeleteDC(hdc);
    }
}

fn choose_folder() {
    if let Some(p) = crate::dialogs::pick_folder(st().hwnd, "Choose the session folder") {
        let folder = p.display().to_string();
        if nihil_core::session::is_inside_temp(&p, &[std::env::temp_dir()]) {
            crate::dialogs::warn(
                st().hwnd,
                "That folder is inside Windows' temporary folder, which Storage Sense can empty. Choose another.",
            );
            return;
        }
        set_value("session", "folder", Value::Str(folder));
        load_values();
    }
}

fn close_rect() -> RECT {
    let hwnd = st().hwnd;
    let r = client_rect(hwnd);
    RECT {
        left: r.right - scale(hwnd, 46),
        top: 0,
        right: r.right,
        bottom: scale(hwnd, 40),
    }
}

fn in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // No Windows title bar here either: the page's own top edge drags it.
    if msg == WM_NCCALCSIZE && wp != 0 {
        let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
        let top = p.rgrc[0].top;
        let r = DefWindowProcW(hwnd, msg, wp, lp);
        p.rgrc[0].top = top;
        if chrome::is_maximized(hwnd) {
            p.rgrc[0].top += chrome::frame_thickness(hwnd);
        }
        return r;
    }
    let s = st();
    if s.hwnd != hwnd {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    match msg {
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
            let frame = chrome::frame_thickness(hwnd);
            if !chrome::is_maximized(hwnd) && pt.y < frame {
                return HTTOP as isize;
            }
            let in_nav = (0..PAGES.len()).any(|i| in_rect(&nav_rect(i), pt.x, pt.y));
            if pt.y < scale(hwnd, 54) && !in_rect(&close_rect(), pt.x, pt.y) && !in_nav {
                return HTCAPTION as isize;
            }
            HTCLIENT as isize
        }
        WM_SIZE => {
            layout();
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let hot = (0..PAGES.len()).find(|i| in_rect(&nav_rect(*i), x, y));
            let close_hot = in_rect(&close_rect(), x, y);
            if hot != s.hot_page || close_hot != s.close_hot {
                s.hot_page = hot;
                s.close_hot = close_hot;
                let mut t = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            s.hot_page = None;
            s.close_hot = false;
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_LBUTTONUP => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            if in_rect(&close_rect(), x, y) {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            if let Some(i) = s.hot_page {
                s.page = i;
                layout();
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wp as HDC;
            let col = chrome::colors();
            SetTextColor(hdc, chrome::cref(col.text));
            SetBkColor(hdc, chrome::cref(col.bar));
            if let Some(wi) = app().target_window() {
                return app().windows[wi].ui.bar_brush as LRESULT;
            }
            GetStockObject(WHITE_BRUSH) as LRESULT
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            let ctl = lp as HWND;
            match id {
                ID_TARGET if code == CBN_SELCHANGE => load_lists(),
                ID_AVAILABLE if code == LBN_DBLCLK as u32 => on_list_button(B_ADD),
                ID_ITEMS if code == LBN_DBLCLK as u32 => on_list_button(B_REMOVE),
                B_ADD | B_REMOVE | B_UP | B_DOWN | B_NEW_MENU | B_RENAME | B_DELETE_MENU
                    if code == BN_CLICKED =>
                {
                    on_list_button(id)
                }
                B_FOLDER if code == BN_CLICKED => choose_folder(),
                B_FILE if code == BN_CLICKED => {
                    if let Some(wi) = app().target_window() {
                        app().run(wi, Action::OpenSettings);
                    }
                }
                B_REGISTER if code == BN_CLICKED => {
                    if let Some(wi) = app().target_window() {
                        app().run(wi, Action::RegisterWithWindows);
                    }
                }
                B_DEFAULT_APPS if code == BN_CLICKED => {
                    if let Some(wi) = app().target_window() {
                        app().run(wi, Action::OpenDefaultApps);
                    }
                }
                _ => {
                    if let Some(c) = s.controls.iter().find(|c| c.hwnd == ctl) {
                        if let Some(f) = c.field {
                            let fire = match f {
                                Field::UiSize
                                | Field::FontSize
                                | Field::LineHeight
                                | Field::CodeSize
                                | Field::TabWidth => code == EN_KILLFOCUS as u32,
                                Field::UiFont | Field::Font | Field::CodeFont => {
                                    code == CBN_SELCHANGE || code == CBN_KILLFOCUS
                                }
                                Field::ShowToolbar
                                | Field::ShowStatus
                                | Field::WordWrap
                                | Field::TabSpaces => code == BN_CLICKED,
                                Field::Folder => false,
                                _ => code == CBN_SELCHANGE,
                            };
                            if fire {
                                // A typed font name is only kept if it changed.
                                let unchanged = match f {
                                    Field::UiFont => combo_text(ctl) == app().settings.interface.font,
                                    Field::Font => combo_text(ctl) == app().settings.editor.font,
                                    Field::CodeFont => combo_text(ctl) == app().settings.editor.code_font,
                                    _ => false,
                                };
                                if !unchanged {
                                    on_field(f, ctl);
                                }
                            }
                        }
                    }
                }
            }
            0
        }
        WM_DESTROY => {
            for f in [s.font, s.title_font] {
                if !f.is_null() {
                    DeleteObject(f as _);
                }
            }
            *s = State::default();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
