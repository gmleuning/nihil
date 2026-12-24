//! nihil: a small tabbed text editor for Windows, modelled on Windows Notepad.
//! See the README for the specification this implements.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod chrome;
#[cfg(windows)]
mod crash;
#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod home;
#[cfg(windows)]
mod register;
#[cfg(windows)]
mod render;
#[cfg(windows)]
mod richedit;
#[cfg(windows)]
mod settings_page;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
fn main() {
    eprintln!("nihil is a Windows app. The platform-independent parts live in the nihil-core crate: run `cargo test -p nihil-core`.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    windows_main::run();
}

#[cfg(windows)]
pub fn on_copy_data(lp: isize) {
    windows_main::on_copy_data(lp)
}

#[cfg(windows)]
mod windows_main {
    use crate::app::{self, app, App};
    use crate::dialogs;
    use crate::win::*;
    use nihil_core::session::{self, SessionFolder};
    use nihil_core::settings::{self, Binding, Settings};
    use nihil_core::shortcut::Chord;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Controls::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const COPYDATA_OPEN: usize = 0x6E69_6869; // "nihi"

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let settings_path = settings_path();
        crate::crash::log_to(settings_path.with_file_name("crash.log"));

        // Used by an installer or by hand.
        if args.iter().any(|a| a == "--unregister") {
            let s = load_settings(&settings_path).0;
            crate::register::unregister(&s.files.register_extensions);
            return;
        }
        if args.iter().any(|a| a == "--register") {
            let s = load_settings(&settings_path).0;
            if let Err(e) = crate::register::register(&s.files.register_extensions) {
                dialogs::warn(std::ptr::null_mut(), &format!("Registration failed: {e}"));
            }
            return;
        }

        let cwd = std::env::current_dir().unwrap_or_default();
        let files: Vec<PathBuf> = args
            .iter()
            .filter(|a| !a.starts_with("--"))
            .map(|a| cwd.join(a))
            .collect();

        // One writer to the session folder: a second copy hands its files to the first and
        // exits (README 5.6).
        let name = wide("Local\\nihil-single-instance");
        unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS && hand_off(&files) {
            return;
        }

        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_TAB_CLASSES
                    | ICC_BAR_CLASSES
                    | ICC_LISTVIEW_CLASSES
                    | ICC_STANDARD_CLASSES,
            };
            InitCommonControlsEx(&icc);
            windows_sys::Win32::System::Ole::OleInitialize(std::ptr::null());
            let lib = wide("Msftedit.dll");
            if windows_sys::Win32::System::LibraryLoader::LoadLibraryW(lib.as_ptr()).is_null() {
                dialogs::warn(std::ptr::null_mut(), "nihil needs RichEdit (Msftedit.dll), which Windows normally includes, and could not load it.");
                return;
            }
        }

        let (mut settings, problems, first_start) = load_settings(&settings_path);
        if !problems.is_empty() {
            dialogs::warn(std::ptr::null_mut(), &format!(
                "The settings file has a mistake, so nihil is starting with the default settings. Your file is unchanged.\n\n{}\n\n{}",
                settings_path.display(),
                problems.join("\n")
            ));
        }

        // On first start, ask where the session folder goes before any window opens
        // (README 5.4). Nothing is created until there is an answer.
        let mut asked = false;
        loop {
            let folder = settings.session.folder.trim().to_string();
            if !folder.is_empty() && !session::is_inside_temp(Path::new(&folder), &temp_dirs()) {
                break;
            }
            let reason = if folder.is_empty() {
                None
            } else {
                Some(format!("{folder} is inside Windows' temporary folder, which Storage Sense can empty. Please choose another place."))
            };
            let Some(chosen) = ask_session_folder(reason.as_deref()) else {
                return;
            };
            let text = std::fs::read_to_string(&settings_path)
                .unwrap_or_else(|_| settings::default_settings_text());
            let text = settings::with_session_folder(&text, &chosen.display().to_string());
            if let Some(dir) = settings_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = session::atomic_write(&settings_path, text.as_bytes()) {
                dialogs::warn(
                    std::ptr::null_mut(),
                    &format!(
                        "Could not write the settings file {}:\n{e}",
                        settings_path.display()
                    ),
                );
            }
            settings.session.folder = chosen.display().to_string();
            asked = true;
        }

        let root = PathBuf::from(&settings.session.folder);
        let read_only = !wait_for_folder(&root);
        if read_only {
            dialogs::warn(std::ptr::null_mut(), &format!(
                "The session folder is not available:\n{}\n\nIts drive may not be connected yet (a cloud drive can take a moment). nihil is opening read-only and will not create or change notes. Start nihil again once the folder is there.",
                root.display()
            ));
        }
        let folder = SessionFolder::new(&root);
        if !read_only {
            recover(&folder);
        }

        // Registration is per user and harmless, so a first start does it, as an installer
        // would (README 6.1).
        if first_start || asked {
            let _ = crate::register::register(&settings.files.register_extensions);
        }

        crate::chrome::start_gdiplus();
        crate::chrome::load_builtin_font();
        crate::ui::register_classes();
        app::install(App::new(settings, settings_path, folder, read_only));
        let a = app();
        if read_only {
            let wi = a.open_window(None);
            let ws = nihil_core::index::WindowState::default();
            crate::ui::show_window(a.windows[wi].hwnd, &ws);
        } else {
            a.restore_session(!files.is_empty());
        }
        if !files.is_empty() {
            if let Some(wi) = a.target_window() {
                a.open_paths(wi, &files);
                if a.active_editor(wi).is_none() && !a.windows[wi].home {
                    a.show_home(wi);
                }
            }
        }
        // Ask Windows to restart nihil with its session after an update restart (README 5.6).
        let restart = wide("--restored");
        unsafe {
            windows_sys::Win32::System::Recovery::RegisterApplicationRestart(restart.as_ptr(), 0)
        };

        message_loop();
    }

    fn message_loop() {
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            if crate::settings_page::pre_translate(&msg) {
                continue;
            }
            if handle_key(&msg) {
                continue;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// Every shortcut comes from the settings file, so keys are matched here rather than
    /// with a fixed accelerator table (README section 4).
    fn handle_key(msg: &MSG) -> bool {
        if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
            return false;
        }
        if !app::started() {
            return false;
        }
        let mut vk = msg.wParam as u16;
        if matches!(
            vk,
            VK_SHIFT
                | VK_CONTROL
                | VK_MENU
                | VK_LWIN
                | VK_RWIN
                | VK_LSHIFT
                | VK_RSHIFT
                | VK_LCONTROL
                | VK_RCONTROL
                | VK_LMENU
                | VK_RMENU
        ) {
            return false;
        }
        // The numeric keypad's plus and minus count as Plus and Minus.
        vk = match vk {
            VK_ADD => 0xBB,
            VK_SUBTRACT => 0xBD,
            other => other,
        };
        let chord = Chord {
            ctrl: key_down(VK_CONTROL),
            alt: key_down(VK_MENU),
            shift: key_down(VK_SHIFT),
            win: key_down(VK_LWIN) || key_down(VK_RWIN),
            key: vk,
        };
        let a = app();
        let root = unsafe { GetAncestor(msg.hwnd, GA_ROOT) };
        let Some(wi) = a.win_index(root) else {
            return false;
        };
        // Keys on the start page: its own first, then the main window's.
        if a.windows[wi].home && msg.hwnd == a.windows[wi].ui.home {
            if let Some(act) = a.keymap.manager.get(&chord).copied() {
                crate::home::run(wi, act);
                return true;
            }
        }
        let c = &a.windows[wi].ui;
        let in_find =
            msg.hwnd == c.find_edit || msg.hwnd == c.replace_edit || msg.hwnd == c.title;
        let in_results = msg.hwnd == c.results;
        if (in_find || in_results)
            && !chord.ctrl
            && !chord.alt
            && matches!(vk, VK_RETURN | VK_ESCAPE | VK_TAB)
        {
            return false;
        }
        if let Some(b) = a.keymap.main.get(&chord).copied() {
            use nihil_core::actions::Action::*;
            // Editing keys in the find box edit the find box.
            if in_find
                && matches!(
                    b,
                    Binding::Action(Undo | Redo | Cut | Copy | Paste | SelectAll)
                )
            {
                return false;
            }
            a.run_binding(wi, b);
            return true;
        }
        // RichEdit has its own formatting shortcuts (Ctrl+E centres, Ctrl+1 changes line
        // spacing...). nihil's formatting is Markdown, so unbound Ctrl shortcuts are
        // swallowed in the editor rather than changing how text looks.
        let in_editor = a.find_editor(msg.hwnd).is_some();
        let printable = matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDE);
        in_editor && chord.ctrl && !chord.alt && printable
    }

    /// Files handed over by a second copy of nihil.
    pub fn on_copy_data(lp: isize) {
        let cds = unsafe { &*(lp as *const COPYDATASTRUCT) };
        if cds.dwData != COPYDATA_OPEN {
            return;
        }
        let units = unsafe {
            std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2)
        };
        let text = String::from_utf16_lossy(units);
        let paths: Vec<PathBuf> = text
            .split('\n')
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        let a = app();
        let wi = if a.settings.files.open_in == "window" && !paths.is_empty() {
            let wi = a.open_window(None);
            a.open_paths(wi, &paths);
            if a.active_editor(wi).is_none() && !a.windows[wi].home {
                a.show_home(wi);
            }
            crate::ui::show_window(
                a.windows[wi].hwnd,
                &nihil_core::index::WindowState::default(),
            );
            wi
        } else {
            let Some(wi) = a.target_window() else { return };
            a.open_paths(wi, &paths);
            wi
        };
        crate::ui::bring_to_front(a.windows[wi].hwnd);
    }

    fn hand_off(files: &[PathBuf]) -> bool {
        let class = wide(crate::ui::MAIN_CLASS);
        // The first copy may still be starting.
        for _ in 0..30 {
            let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
            if !hwnd.is_null() {
                let text: String = files
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                let data: Vec<u16> = text.encode_utf16().collect();
                let cds = COPYDATASTRUCT {
                    dwData: COPYDATA_OPEN,
                    cbData: (data.len() * 2) as u32,
                    lpData: data.as_ptr() as _,
                };
                unsafe {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    AllowSetForegroundWindow(pid);
                    SendMessageW(hwnd, WM_COPYDATA, 0, &cds as *const _ as isize);
                }
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }

    fn settings_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("nihil").join("settings.toml")
    }

    /// Reads the settings, writing a complete default file if there is none.
    fn load_settings(path: &Path) -> (Settings, Vec<String>, bool) {
        match std::fs::read_to_string(path) {
            Ok(text) => match Settings::parse(&text) {
                Ok(s) => (s, Vec::new(), false),
                Err(p) => {
                    // Keep the folder if it can be read, so the session still opens.
                    let mut d = Settings::default();
                    if let Ok(v) = text.parse::<toml::Table>() {
                        if let Some(f) = v
                            .get("session")
                            .and_then(|s| s.get("folder"))
                            .and_then(|f| f.as_str())
                        {
                            d.session.folder = f.to_string();
                        }
                    }
                    (d, p.iter().map(|x| x.to_string()).collect(), false)
                }
            },
            // First start. Nothing is written until the person says where notes go
            // (README 5.4); the settings file is written with that answer.
            Err(_) => (Settings::default(), Vec::new(), true),
        }
    }

    fn temp_dirs() -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = ["TEMP", "TMP"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .collect();
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            v.push(PathBuf::from(l).join("Temp"));
        }
        if let Some(w) = std::env::var_os("SystemRoot") {
            v.push(PathBuf::from(w).join("Temp"));
        }
        v
    }

    /// Google Drive for desktop shows "My Drive" on its own drive letter.
    fn google_drive() -> Option<PathBuf> {
        ('D'..='Z')
            .map(|d| PathBuf::from(format!("{d}:\\My Drive")))
            .find(|p| p.is_dir())
    }

    fn ask_session_folder(reason: Option<&str>) -> Option<PathBuf> {
        let profile = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\"));
        let local = profile.join("nihil");
        let gdrive = google_drive().map(|g| g.join("nihil"));
        loop {
            let local_label = format!("In my user profile\n{}", local.display());
            let gd_label = gdrive.as_ref().map(|g| {
                format!(
                    "In Google Drive\n{}\nNotes follow you between computers.",
                    g.display()
                )
            });
            let mut buttons: Vec<(i32, &str)> = vec![(1, &local_label)];
            if let Some(l) = &gd_label {
                buttons.push((2, l));
            }
            buttons.push((3, "Choose another folder…"));
            let content = format!(
                "{}Every tab is a file in this folder: open tabs in \"open\", closed ones in \"shut\". Nothing is ever deleted by nihil. You can change the folder later in the settings file.",
                reason.map(|r| format!("{r}\n\n")).unwrap_or_default()
            );
            let choice = dialogs::choose(
                std::ptr::null_mut(),
                "nihil",
                "Where should nihil keep your notes?",
                &content,
                &buttons,
                true,
                0,
            );
            let chosen = match choice {
                1 => Some(local.clone()),
                2 => gdrive.clone(),
                3 => match dialogs::pick_folder(
                    std::ptr::null_mut(),
                    "Choose the folder for nihil's notes",
                ) {
                    Some(p) => Some(p),
                    None => continue,
                },
                _ => None,
            }?;
            if session::is_inside_temp(&chosen, &temp_dirs()) {
                dialogs::warn(std::ptr::null_mut(), "That folder is inside Windows' temporary folder, which Storage Sense can empty. Please choose another place.");
                continue;
            }
            return Some(chosen);
        }
    }

    /// Waits briefly for a session folder on a drive that is not there yet (README 5.4).
    fn wait_for_folder(root: &Path) -> bool {
        for _ in 0..10 {
            if root.is_dir() {
                return SessionFolder::new(root).ensure().is_ok();
            }
            let drive_ok = root.ancestors().last().is_some_and(|d| d.exists())
                && root
                    .components()
                    .next()
                    .is_some_and(|c| Path::new(c.as_os_str()).join("\\").exists());
            if drive_ok && std::fs::create_dir_all(root).is_ok() {
                return SessionFolder::new(root).ensure().is_ok();
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        false
    }

    /// Offers versions left behind by a write that did not finish (README 5.3).
    fn recover(folder: &SessionFolder) {
        for r in folder.find_recoveries() {
            let name = r
                .note
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let c = dialogs::choose(
                std::ptr::null_mut(),
                "nihil",
                &format!("A newer version of \"{name}\" was found"),
                "nihil was stopped while saving this note. The newer version may hold your last few seconds of typing.",
                &[(1, "Use the newer version"), (2, "Keep the note as it is, and keep the newer version beside it")],
                true,
                2,
            );
            let result = if c == 1 {
                SessionFolder::accept_recovery(&r).map(|_| ())
            } else {
                SessionFolder::keep_recovery_aside(&r).map(|_| ())
            };
            if let Err(e) = result {
                dialogs::warn(
                    std::ptr::null_mut(),
                    &format!("Could not recover {name}: {e}"),
                );
            }
        }
    }
}
