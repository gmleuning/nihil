//! Registering nihil with Windows so it shows in Default apps and Open with (README 6.1).
//!
//! Everything is written under HKEY_CURRENT_USER, so no administrator rights are needed.
//! nihil never sets itself as the default: since Windows 8 that choice belongs to the
//! person, in Settings or with "Always use this app" in Open with.

use crate::win::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

pub const APP_NAME: &str = "nihil";
const CAPABILITIES: &str = r"Software\nihil\Capabilities";
const DESCRIPTION: &str =
    "A small tabbed text editor for plain text and Markdown that never loses what you type.";

fn progid(ext: &str) -> String {
    format!("nihil.{}", ext.trim_start_matches('.').to_ascii_lowercase())
}

fn set_string(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let k = wide(subkey);
    let n = name.map(wide);
    let v = wide(value);
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            n.as_ref().map(|n| n.as_ptr()).unwrap_or(std::ptr::null()),
            REG_SZ,
            v.as_ptr() as _,
            (v.len() * 2) as u32,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(format!(
            "could not write HKEY_CURRENT_USER\\{subkey} (error {r})"
        ))
    }
}

fn set_empty(subkey: &str, name: &str) -> Result<(), String> {
    let k = wide(subkey);
    let n = wide(name);
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            n.as_ptr(),
            REG_NONE,
            std::ptr::null(),
            0,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(format!(
            "could not write HKEY_CURRENT_USER\\{subkey} (error {r})"
        ))
    }
}

fn delete_tree(subkey: &str) {
    let k = wide(subkey);
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
    let k = wide(subkey);
    unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, k.as_ptr()) };
}

fn delete_value(subkey: &str, name: &str) {
    let k = wide(subkey);
    let n = wide(name);
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) };
}

fn type_name(ext: &str) -> String {
    match ext {
        "md" | "markdown" => "Markdown document".into(),
        "txt" => "Text document".into(),
        other => format!("{} file", other.to_ascii_uppercase()),
    }
}

/// Writes nihil's registration for the given file types.
pub fn register(extensions: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().into_owned();
    let command = format!("\"{exe}\" \"%1\"");
    // Files get the circle alone (icon resource 2); the program itself keeps the full logo,
    // which comes from the exe. Windows shows the DefaultIcon of whichever key the user's
    // choice points to (nihil's file type, or Applications\nihil.exe), so both get it.
    let file_icon = format!("\"{exe}\",-2");
    let app_key = r"Software\Classes\Applications\nihil.exe";

    // Capabilities: name, description and file types. Without the description Windows
    // leaves the app out of Default apps.
    set_string(CAPABILITIES, Some("ApplicationName"), APP_NAME)?;
    set_string(CAPABILITIES, Some("ApplicationDescription"), DESCRIPTION)?;
    set_string(
        r"Software\RegisteredApplications",
        Some(APP_NAME),
        CAPABILITIES,
    )?;

    set_string(app_key, Some("FriendlyAppName"), APP_NAME)?;
    set_string(&format!(r"{app_key}\DefaultIcon"), None, &file_icon)?;
    set_string(&format!(r"{app_key}\shell\open\command"), None, &command)?;

    for ext in extensions {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        if ext.is_empty() {
            continue;
        }
        let pid = progid(&ext);
        let dot = format!(".{ext}");
        set_string(&format!(r"Software\Classes\{pid}"), None, &type_name(&ext))?;
        set_string(&format!(r"Software\Classes\{pid}\DefaultIcon"), None, &file_icon)?;
        set_string(
            &format!(r"Software\Classes\{pid}\shell\open\command"),
            None,
            &command,
        )?;
        set_string(
            &format!(r"{CAPABILITIES}\FileAssociations"),
            Some(&dot),
            &pid,
        )?;
        set_empty(&format!(r"Software\Classes\{dot}\OpenWithProgids"), &pid)?;
        set_empty(&format!(r"{app_key}\SupportedTypes"), &dot)?;
    }
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    Ok(())
}

/// Removes every registry entry nihil writes, and nothing else (README 6.1). A file type
/// whose default was nihil goes back to Windows choosing.
pub fn unregister(extensions: &[String]) {
    let mut exts: Vec<String> = extensions
        .iter()
        .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
        .collect();
    for e in ["txt", "md", "markdown"] {
        if !exts.iter().any(|x| x == e) {
            exts.push(e.into());
        }
    }
    for ext in &exts {
        let pid = progid(ext);
        delete_tree(&format!(r"Software\Classes\{pid}"));
        delete_value(&format!(r"Software\Classes\.{ext}\OpenWithProgids"), &pid);
    }
    delete_tree(r"Software\Classes\Applications\nihil.exe");
    delete_tree(r"Software\nihil");
    delete_value(r"Software\RegisteredApplications", APP_NAME);
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
}

/// Opens Windows Settings at nihil's own Default apps page (Windows 11 with the April 2023
/// update or later; older versions show the Default apps page itself).
pub fn open_default_apps() {
    shell_open(
        &format!("ms-settings:defaultapps?registeredAppUser={APP_NAME}"),
        None,
    );
}
