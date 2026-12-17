//! Standard Windows dialogs.

use crate::win::*;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::*;

/// `.txt` and `.md` together by default (README section 4); other types under All files.
const FILTER: &str = "Text and Markdown (*.txt;*.md;*.markdown)\0*.txt;*.md;*.markdown\0Text (*.txt)\0*.txt\0Markdown (*.md;*.markdown)\0*.md;*.markdown\0All files (*.*)\0*.*\0\0";

pub fn open_files(owner: HWND) -> Vec<PathBuf> {
    let filter: Vec<u16> = FILTER.encode_utf16().collect();
    let mut buf = vec![0u16; 32 * 1024];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_ALLOWMULTISELECT;
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return Vec::new();
    }
    // Multi-select returns the folder, then each name, separated by nulls.
    let parts: Vec<String> = buf
        .split(|c| *c == 0)
        .take_while(|p| !p.is_empty())
        .map(String::from_utf16_lossy)
        .collect();
    match parts.len() {
        0 => Vec::new(),
        1 => vec![PathBuf::from(&parts[0])],
        _ => parts[1..]
            .iter()
            .map(|n| Path::new(&parts[0]).join(n))
            .collect(),
    }
}

pub fn save_file(owner: HWND, suggested: &str, markdown: bool) -> Option<PathBuf> {
    let filter: Vec<u16> = FILTER.encode_utf16().collect();
    let mut buf = vec![0u16; 4096];
    for (i, u) in suggested.encode_utf16().take(4000).enumerate() {
        buf[i] = u;
    }
    let ext = wide(if markdown { "md" } else { "txt" });
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrDefExt = ext.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
    if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
        return None;
    }
    Some(path_from_wide(&buf))
}

pub fn pick_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    let t = wide(title);
    let mut name = vec![0u16; 260];
    let bi = BROWSEINFOW {
        hwndOwner: owner,
        pidlRoot: std::ptr::null_mut(),
        pszDisplayName: name.as_mut_ptr(),
        lpszTitle: t.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        lpfn: None,
        lParam: 0,
        iImage: 0,
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path = vec![0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr());
        windows_sys::Win32::System::Com::CoTaskMemFree(pidl as _);
        (ok != 0).then(|| path_from_wide(&path))
    }
}

/// A task dialog with custom buttons. Returns the chosen button's id, or `cancel_id`
/// when closed.
pub fn choose(
    owner: HWND,
    title: &str,
    main: &str,
    content: &str,
    buttons: &[(i32, &str)],
    command_links: bool,
    cancel_id: i32,
) -> i32 {
    let t = wide(title);
    let m = wide(main);
    let c = wide(content);
    let texts: Vec<Vec<u16>> = buttons.iter().map(|(_, s)| wide(s)).collect();
    let btns: Vec<TASKDIALOG_BUTTON> = buttons
        .iter()
        .zip(&texts)
        .map(|((id, _), w)| TASKDIALOG_BUTTON {
            nButtonID: *id,
            pszButtonText: w.as_ptr(),
        })
        .collect();
    let mut cfg = TASKDIALOGCONFIG::default();
    cfg.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    cfg.hwndParent = owner;
    cfg.hInstance = instance();
    cfg.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION
        | TDF_POSITION_RELATIVE_TO_WINDOW
        | if command_links {
            TDF_USE_COMMAND_LINKS
        } else {
            0
        };
    cfg.dwCommonButtons = TDCBF_CANCEL_BUTTON;
    cfg.pszWindowTitle = t.as_ptr();
    cfg.pszMainInstruction = m.as_ptr();
    cfg.pszContent = c.as_ptr();
    cfg.cButtons = btns.len() as u32;
    cfg.pButtons = btns.as_ptr();
    cfg.nDefaultButton = buttons.first().map(|b| b.0).unwrap_or(0);
    let mut pressed = 0i32;
    let hr = unsafe {
        TaskDialogIndirect(
            &cfg,
            &mut pressed,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if hr != 0 || pressed == windows_sys::Win32::UI::WindowsAndMessaging::IDCANCEL {
        cancel_id
    } else {
        pressed
    }
}

pub fn info(owner: HWND, text: &str) {
    message_box(
        owner,
        text,
        "nihil",
        windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
            | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
    );
}

pub fn warn(owner: HWND, text: &str) {
    message_box(
        owner,
        text,
        "nihil",
        windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
            | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONWARNING,
    );
}

pub fn yes_no(owner: HWND, text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    message_box(owner, text, "nihil", MB_YESNO | MB_ICONQUESTION) == IDYES
}
