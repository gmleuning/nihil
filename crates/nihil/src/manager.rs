//! The session manager (README section 4): a view of the session folder, open and shut.

use crate::app::{app, same_path};
use crate::dialogs;
use crate::win::*;
use nihil_core::actions::Action;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "nihil.SessionManager";
const ID_LIST: usize = 10;
const ID_SUMMARY: usize = 11;
const BUTTONS: &[(usize, Action)] = &[
    (20, Action::ManagerSwitch),
    (21, Action::ManagerShut),
    (22, Action::ManagerReopen),
    (23, Action::ManagerDelete),
    (24, Action::ManagerOpenFolder),
];

struct Row {
    path: PathBuf,
    open: bool,
}

static mut ROWS: Vec<Row> = Vec::new();
static mut LIST: HWND = std::ptr::null_mut();
static mut SUMMARY: HWND = std::ptr::null_mut();

#[allow(static_mut_refs)]
fn rows() -> &'static mut Vec<Row> {
    unsafe { &mut ROWS }
}

pub fn register_class() {
    unsafe {
        let class = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance(),
            hIcon: LoadIconW(instance(), 1 as _),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: LoadIconW(instance(), 1 as _),
        };
        RegisterClassExW(&wc);
    }
}

pub fn open() {
    let a = app();
    if !a.manager.is_null() {
        refresh();
        crate::ui::bring_to_front(a.manager);
        return;
    }
    let owner = a
        .target_window()
        .map(|i| a.windows[i].hwnd)
        .unwrap_or(std::ptr::null_mut());
    let class = wide(CLASS);
    let title = wide("Session manager - nihil");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            820,
            560,
            owner,
            std::ptr::null_mut(),
            instance(),
            std::ptr::null(),
        )
    };
    a.manager = hwnd;
    let font = ui_font(hwnd);
    let summary = child(hwnd, "STATIC", "", 0, 0, ID_SUMMARY);
    set_font(summary, font);
    let list = child(
        hwnd,
        "SysListView32",
        "",
        (LVS_REPORT | LVS_SHOWSELALWAYS) as u32 | WS_TABSTOP | WS_BORDER,
        0,
        ID_LIST,
    );
    set_font(list, font);
    send(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        0,
        (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize,
    );
    for (i, (name, w)) in [
        ("Name", 300),
        ("Group", 60),
        ("Size", 70),
        ("Last edited", 130),
        ("Belongs to", 300),
    ]
    .iter()
    .enumerate()
    {
        let mut t = wide(name);
        let col = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: (*w as f32 * dpi_scale(hwnd)) as i32,
            pszText: t.as_mut_ptr(),
            ..unsafe { std::mem::zeroed() }
        };
        send(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
    }
    for (id, act) in BUTTONS {
        let label = match app()
            .keymap
            .manager
            .iter()
            .find(|(_, a)| *a == act)
            .map(|(c, _)| c.to_string())
        {
            Some(k) => format!("{} ({k})", act.label()),
            None => act.label().to_string(),
        };
        let b = child(
            hwnd,
            "BUTTON",
            &label,
            BS_PUSHBUTTON as u32 | WS_TABSTOP,
            0,
            *id,
        );
        set_font(b, font);
    }
    unsafe {
        LIST = list;
        SUMMARY = summary;
    }
    refresh();
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetFocus(list);
    }
    layout(hwnd);
}

#[allow(static_mut_refs)]
fn list() -> HWND {
    unsafe { LIST }
}

/// Re-reads the session folder: whatever the manager shows is what is on disk.
pub fn refresh() {
    let a = app();
    if a.manager.is_null() {
        return;
    }
    let lv = list();
    let keep: Vec<PathBuf> = selected()
        .iter()
        .filter_map(|i| rows().get(*i))
        .map(|r| r.path.clone())
        .collect();
    send(lv, LVM_DELETEALLITEMS, 0, 0);
    rows().clear();
    let listing = a.session.list().unwrap_or_default();
    let mut tabs_by_file: Vec<(PathBuf, String, bool)> = Vec::new();
    for w in &a.windows {
        for t in &w.tabs {
            if let Some(f) = &t.file {
                tabs_by_file.push((
                    f.clone(),
                    t.original
                        .as_ref()
                        .map(|o| o.display().to_string())
                        .unwrap_or_default(),
                    t.original_unsaved,
                ));
            }
        }
    }
    let mut i = 0;
    for (entries, open) in [(&listing.open, true), (&listing.shut, false)] {
        for e in entries {
            let (belongs, unsaved) = if open {
                tabs_by_file
                    .iter()
                    .find(|(f, _, _)| same_path(f, &e.path))
                    .map(|(_, o, u)| (o.clone(), *u))
                    .unwrap_or_default()
            } else {
                let u = a.index.unsaved_originals.iter().find(|u| u.file == e.name);
                (
                    u.map(|u| u.original.clone()).unwrap_or_default(),
                    u.is_some(),
                )
            };
            let belongs = if unsaved {
                format!("{belongs}  (original not saved)")
            } else {
                belongs
            };
            let cells = [
                e.name.clone(),
                if open { "Open".into() } else { "Shut".into() },
                human_size(e.size),
                human_time(e.modified),
                belongs,
            ];
            let mut first = wide(&cells[0]);
            let item = LVITEMW {
                mask: LVIF_TEXT,
                iItem: i,
                iSubItem: 0,
                pszText: first.as_mut_ptr(),
                ..unsafe { std::mem::zeroed() }
            };
            send(lv, LVM_INSERTITEMW, 0, &item as *const _ as isize);
            for (col, text) in cells.iter().enumerate().skip(1) {
                let mut t = wide(text);
                let sub = LVITEMW {
                    mask: LVIF_TEXT,
                    iItem: i,
                    iSubItem: col as i32,
                    pszText: t.as_mut_ptr(),
                    ..unsafe { std::mem::zeroed() }
                };
                send(lv, LVM_SETITEMW, 0, &sub as *const _ as isize);
            }
            if keep.contains(&e.path) {
                let mut st: LVITEMW = unsafe { std::mem::zeroed() };
                st.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                st.state = LVIS_SELECTED | LVIS_FOCUSED;
                send(lv, LVM_SETITEMSTATE, i as usize, &st as *const _ as isize);
            }
            rows().push(Row {
                path: e.path.clone(),
                open,
            });
            i += 1;
        }
    }
    let summary = format!(
        "{} open, {} shut, {} in all.   {}",
        listing.open.len(),
        listing.shut.len(),
        human_size(listing.total_size()),
        a.session.root.display()
    );
    #[allow(static_mut_refs)]
    set_text(unsafe { SUMMARY }, &summary);
}

fn selected() -> Vec<usize> {
    let lv = list();
    let mut v = Vec::new();
    let mut i = -1isize;
    loop {
        i = send(lv, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
        if i < 0 {
            break;
        }
        v.push(i as usize);
    }
    v
}

pub fn run(act: Action) {
    let a = app();
    let Some(wi) = a.target_window() else { return };
    let sel: Vec<(PathBuf, bool)> = selected()
        .iter()
        .filter_map(|i| rows().get(*i))
        .map(|r| (r.path.clone(), r.open))
        .collect();
    match act {
        Action::ManagerSwitch => {
            if let Some((p, true)) = sel.first() {
                a.open_path(wi, p);
            } else if let Some((p, false)) = sel.first() {
                a.open_path(wi, p);
            }
        }
        Action::ManagerShut => {
            for (p, open) in &sel {
                if !*open {
                    continue;
                }
                let found = a.windows.iter().enumerate().find_map(|(w, win)| {
                    win.tabs
                        .iter()
                        .position(|t| t.file.as_ref().is_some_and(|f| same_path(f, p)))
                        .map(|t| (w, t))
                });
                match found {
                    Some((w, t)) => a.close_tab(w, t),
                    // A file in open with no tab (added in Explorer while running).
                    None => {
                        let _ = a.session.shut(p);
                    }
                }
                if a.exiting {
                    return;
                }
            }
        }
        Action::ManagerReopen => {
            for (p, open) in &sel {
                if !*open {
                    a.open_path(wi, p);
                }
            }
        }
        Action::ManagerDelete => {
            if sel.is_empty() {
                return;
            }
            let names: Vec<String> = sel
                .iter()
                .map(|(p, _)| {
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                })
                .collect();
            if !dialogs::yes_no(
                a.manager,
                &format!(
                    "Delete {} for good? This cannot be undone.\n\n{}",
                    if names.len() == 1 {
                        "this note"
                    } else {
                        "these notes"
                    },
                    names.join("\n")
                ),
            ) {
                return;
            }
            for (p, open) in &sel {
                if *open {
                    let found = a.windows.iter().enumerate().find_map(|(w, win)| {
                        win.tabs
                            .iter()
                            .position(|t| t.file.as_ref().is_some_and(|f| same_path(f, p)))
                            .map(|t| (w, t))
                    });
                    if let Some((w, t)) = found {
                        a.close_tab(w, t);
                        if a.exiting {
                            return;
                        }
                    }
                    let shut = a.session.shut_dir().join(p.file_name().unwrap_or_default());
                    let _ = std::fs::remove_file(&shut);
                }
                let _ = std::fs::remove_file(p);
            }
        }
        Action::ManagerOpenFolder => shell_open(&a.session.root.display().to_string(), None),
        Action::ManagerClose => unsafe {
            DestroyWindow(a.manager);
        },
        _ => {}
    }
    if !a.manager.is_null() {
        refresh();
    }
}

fn layout(hwnd: HWND) {
    let r = client_rect(hwnd);
    let s = |px: i32| (px as f32 * dpi_scale(hwnd)) as i32;
    #[allow(static_mut_refs)]
    move_window(unsafe { SUMMARY }, s(8), s(8), r.right - s(16), s(20));
    let bh = s(28);
    move_window(
        list(),
        s(8),
        s(32),
        r.right - s(16),
        r.bottom - s(32) - bh - s(16),
    );
    let mut x = s(8);
    for (id, _) in BUTTONS {
        let b = unsafe { GetDlgItem(hwnd, *id as i32) };
        let w = s(150);
        move_window(b, x, r.bottom - bh - s(8), w, bh);
        x += w + s(6);
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            layout(hwnd);
            0
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            if let Some((_, act)) = BUTTONS.iter().find(|(i, _)| *i == id) {
                run(*act);
            }
            0
        }
        WM_NOTIFY => {
            let hdr = &*(lp as *const NMHDR);
            if hdr.idFrom == ID_LIST && hdr.code == NM_DBLCLK {
                run(Action::ManagerSwitch);
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) != 0 {
                refresh();
                SetFocus(list());
            }
            0
        }
        WM_DESTROY => {
            app().manager = std::ptr::null_mut();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
