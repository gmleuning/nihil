//! nihil's state and behaviour: tabs, the session folder, autosave, saving, find and
//! replace, folding and the actions behind every menu item and shortcut.
//!
//! The app runs on one thread (plus the background writer). Its state lives in one global
//! reached through [`app`], as is usual for a Win32 program whose window procedures are
//! called back by Windows.

use crate::dialogs;
use crate::register;
use crate::render::{self, Palette, RenderInput, View};
use crate::richedit::{Editor, Positions};
use crate::ui;
use crate::win::*;
use nihil_core::actions::Action;
use nihil_core::edit::{self, Edit};
use nihil_core::find::{self, Search};
use nihil_core::index::{Index, TabState, UnsavedOriginal, WindowState};
use nihil_core::markdown::{self, Doc, FoldMark};
use nihil_core::session::{self, SessionFolder};
use nihil_core::settings::{Binding, Keymap, Settings};
use nihil_core::textfile::{self, Encoding, LineEnding};
use nihil_core::writer::Writer;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::Foundation::HWND;

pub struct Tab {
    pub id: u64,
    /// The tab's file in `open`: a note, or the working copy of a file from elsewhere.
    /// `None` only for a large file opened without a working copy.
    pub file: Option<PathBuf>,
    /// For a file from elsewhere: the original.
    pub original: Option<PathBuf>,
    pub original_unsaved: bool,
    pub original_missing: bool,
    pub original_mtime: Option<SystemTime>,
    pub encoding: Encoding,
    pub line_ending: LineEnding,
    pub editor: Option<Editor>,
    pub view: View,
    pub large: bool,
    pub word_wrap: bool,
    /// Heading line numbers (from 0) that are folded.
    pub folded: Vec<usize>,
    pub caret: usize,
    pub scroll_line: usize,
    pub zoom: u32,
    /// The note's file is behind the editor.
    pub pending_write: bool,
    pub last_edit: Option<Instant>,
    pub first_pending: Option<Instant>,
    pub render_due: Option<Instant>,
    /// An input method is composing a syllable. The note must not be restyled meanwhile.
    pub composing: bool,
    /// An input method has touched the note, which RichEdit does not always report as a change.
    pub check_text: bool,
    /// The styling the editor has, or `None` if it is not known.
    pub styled: Option<render::Styled>,
    /// The count in the status bar, with the view and mode it was made for.
    pub count: Option<(View, String, String)>,
    /// The text has changed since it was counted.
    pub count_due: bool,
    /// The Markdown as of the last render. Its offsets are into the text as it was then, so
    /// they must not be used to slice `text`, which is updated on every keystroke.
    pub doc: Option<Doc>,
    /// The fold arrows, kept in step with every edit so that painting needs no text.
    pub fold_marks: Vec<FoldMark>,
    pub text_len: usize,
    pub text: String,
    pub reveal_line: Option<usize>,
    pub caret_line: usize,
    pub line_count: usize,
    pub notice: Option<String>,
}

impl Tab {
    /// Takes the editor's text after an edit.
    fn follow_edit(&mut self, text: String) {
        if let Some(st) = &mut self.styled {
            st.follow_edit(&self.text, &text);
        }
        self.text = text;
    }

    pub fn new(id: u64) -> Tab {
        Tab {
            id,
            file: None,
            original: None,
            original_unsaved: false,
            original_missing: false,
            original_mtime: None,
            encoding: Encoding::Utf8,
            line_ending: LineEnding::Crlf,
            editor: None,
            view: View::Plain,
            large: false,
            word_wrap: true,
            folded: Vec::new(),
            caret: 0,
            scroll_line: 0,
            zoom: 100,
            pending_write: false,
            last_edit: None,
            first_pending: None,
            render_due: None,
            composing: false,
            check_text: false,
            styled: None,
            count: None,
            count_due: false,
            doc: None,
            fold_marks: Vec::new(),
            text_len: 0,
            text: String::new(),
            reveal_line: None,
            caret_line: 0,
            line_count: 1,
            notice: None,
        }
    }

    /// The file shown in the tab and title bar.
    pub fn shown_path(&self) -> Option<&Path> {
        self.original.as_deref().or(self.file.as_deref())
    }

    pub fn label(&self) -> String {
        let name = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        match (&self.original, &self.file) {
            (Some(o), _) => {
                let mut s = name(o);
                if self.original_unsaved {
                    s.push_str(" \u{2022}");
                }
                s
            }
            (None, Some(f)) => session::tab_label(&name(f)),
            _ => String::from("?"),
        }
    }

    pub fn is_markdown_file(&self, s: &Settings) -> bool {
        self.shown_path()
            .and_then(|p| p.extension())
            .is_some_and(|e| s.is_markdown_extension(&e.to_string_lossy()))
    }
}

fn tab_identity(tab: &Tab) -> String {
    if let Some(file) = &tab.file {
        if let Some(name) = file.file_name() {
            return format!("file:{}", name.to_string_lossy());
        }
    }
    tab.original
        .as_ref()
        .map(|path| format!("path:{}", path.display()))
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindMode {
    Find,
    Replace,
    GoTo,
}

pub struct Win {
    pub id: u32,
    pub hwnd: HWND,
    pub ui: ui::Controls,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub find_visible: bool,
    pub find_mode: FindMode,
    pub results_visible: bool,
    pub results: Vec<(u64, usize)>,
    pub status_message: String,
    /// The start page is showing instead of a tab.
    pub home: bool,
    /// Stable ids of two tabs shown together in the editor area.
    pub split: Option<(u64, u64)>,
}

pub struct App {
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub keymap: Keymap,
    pub session: SessionFolder,
    pub read_only: bool,
    pub index: Index,
    pub windows: Vec<Win>,
    pub next_window_id: u32,
    pub next_tab_id: u64,
    pub writer: Writer,
    pub palette: Palette,
    pub dark: bool,
    pub last_window: u32,
    pub index_dirty: bool,
    pub last_index_write: Instant,
    /// The index as last queued, so that an unchanged one is not written again.
    pub last_index: String,
    pub last_disk_check: Instant,
    pub prompting: bool,
    pub exiting: bool,
}

static mut APP: Option<App> = None;

/// The app's state. Only ever used on the UI thread.
#[allow(static_mut_refs)]
pub fn app() -> &'static mut App {
    unsafe { APP.as_mut().expect("app not started") }
}

#[allow(static_mut_refs)]
pub fn install(a: App) {
    unsafe { APP = Some(a) };
}

#[allow(static_mut_refs)]
pub fn started() -> bool {
    unsafe { APP.is_some() }
}

pub fn is_dark(s: &Settings) -> bool {
    match s.theme.mode.as_str() {
        "dark" => true,
        "light" => false,
        _ => crate::ui::system_uses_dark(),
    }
}

impl App {
    pub fn new(
        settings: Settings,
        settings_path: PathBuf,
        session: SessionFolder,
        read_only: bool,
    ) -> App {
        let (keymap, _) = settings.keymap(None);
        let dark = is_dark(&settings);
        let palette = Palette::from(if dark {
            &settings.theme.dark
        } else {
            &settings.theme.light
        });
        App {
            settings,
            settings_path,
            keymap,
            session,
            read_only,
            index: Index::default(),
            windows: Vec::new(),
            next_window_id: 1,
            next_tab_id: 1,
            writer: Writer::start(),
            palette,
            dark,
            last_window: 0,
            index_dirty: false,
            last_index_write: Instant::now(),
            last_index: String::new(),
            last_disk_check: Instant::now(),
            prompting: false,
            exiting: false,
        }
    }

    // ---- lookup ---------------------------------------------------------------------------

    pub fn win_index(&self, hwnd: HWND) -> Option<usize> {
        self.windows.iter().position(|w| w.hwnd == hwnd)
    }

    pub fn win_by_id(&self, id: u32) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }

    pub fn find_editor(&self, hwnd: HWND) -> Option<(usize, usize)> {
        for (wi, w) in self.windows.iter().enumerate() {
            for (ti, t) in w.tabs.iter().enumerate() {
                if t.editor.is_some_and(|e| e.hwnd == hwnd) {
                    return Some((wi, ti));
                }
            }
        }
        None
    }

    pub fn find_tab(&self, id: u64) -> Option<(usize, usize)> {
        for (wi, w) in self.windows.iter().enumerate() {
            if let Some(ti) = w.tabs.iter().position(|t| t.id == id) {
                return Some((wi, ti));
            }
        }
        None
    }

    pub fn find_tab_by_path(&self, path: &Path) -> Option<(usize, usize)> {
        let same = |a: &Path| same_path(a, path);
        for (wi, w) in self.windows.iter().enumerate() {
            for (ti, t) in w.tabs.iter().enumerate() {
                if t.original.as_deref().is_some_and(same) || t.file.as_deref().is_some_and(same) {
                    return Some((wi, ti));
                }
            }
        }
        None
    }

    /// The window that should receive files opened from Explorer.
    pub fn target_window(&self) -> Option<usize> {
        self.win_by_id(self.last_window)
            .or(if self.windows.is_empty() {
                None
            } else {
                Some(0)
            })
    }

    fn alloc_tab(&mut self) -> Tab {
        let t = Tab::new(self.next_tab_id);
        self.next_tab_id += 1;
        t
    }

    fn new_note_encoding(&self) -> (Encoding, LineEnding) {
        (
            Encoding::from_setting(&self.settings.files.new_note_encoding)
                .unwrap_or(Encoding::Utf8),
            LineEnding::from_setting(&self.settings.files.new_note_line_ending)
                .unwrap_or(LineEnding::Crlf),
        )
    }

    fn default_view(&self, t: &Tab) -> View {
        if t.large || !t.is_markdown_file(&self.settings) {
            View::Plain
        } else {
            View::Formatted
        }
    }

    // ---- windows ------------------------------------------------------------------------------

    pub fn open_window(&mut self, state: Option<&WindowState>) -> usize {
        let id = match state {
            Some(s) if s.id > 0 && self.win_by_id(s.id).is_none() => s.id,
            _ => self.next_window_id,
        };
        self.next_window_id = self.next_window_id.max(id + 1);
        let (hwnd, controls) = ui::create_window(state);
        self.windows.push(Win {
            id,
            hwnd,
            ui: controls,
            tabs: Vec::new(),
            active: 0,
            find_visible: false,
            find_mode: FindMode::Find,
            results_visible: false,
            results: Vec::new(),
            status_message: String::new(),
            home: false,
            split: None,
        });
        self.last_window = id;
        self.windows.len() - 1
    }

    /// Restores the session from the index and the files in `open` (README 5.1).
    pub fn restore_session(&mut self, opening_files: bool) {
        let listing = self.session.list().unwrap_or_default();
        let files: Vec<(String, Option<SystemTime>)> = listing
            .open
            .iter()
            .map(|e| (e.name.clone(), e.modified))
            .collect();
        let index = std::fs::read_to_string(self.session.index_path())
            .ok()
            .and_then(|t| Index::parse(&t))
            .unwrap_or_default();
        let index = index.reconcile(&files);

        // Notes that cannot be read are left where they are and named (README 5.3).
        let mut unreadable = Vec::new();
        let windows = index.windows.clone();
        self.index = Index {
            tabs: Vec::new(),
            windows: Vec::new(),
            ..index.clone()
        };
        for ws in &windows {
            let wi = self.open_window(Some(ws));
            for ts in index.tabs.iter().filter(|t| t.window == ws.id) {
                let mut t = self.alloc_tab();
                if !ts.file.is_empty() {
                    let p = self.session.open_dir().join(&ts.file);
                    if std::fs::File::open(&p).is_err() {
                        unreadable.push(ts.file.clone());
                        continue;
                    }
                    t.file = Some(p);
                }
                if !ts.original.is_empty() {
                    t.original = Some(PathBuf::from(&ts.original));
                    t.original_unsaved = ts.original_unsaved;
                }
                t.large = ts.file.is_empty();
                t.caret = ts.caret;
                t.scroll_line = ts.scroll_line;
                t.folded = ts.folded.clone();
                t.view = View::parse(&ts.view).unwrap_or_else(|| self.default_view(&t));
                t.word_wrap = self.settings.editor.word_wrap && !t.large;
                self.windows[wi].tabs.push(t);
            }
            if !ws.split_first.is_empty() && !ws.split_second.is_empty() {
                let first = self.windows[wi]
                    .tabs
                    .iter()
                    .find(|t| tab_identity(t) == ws.split_first)
                    .map(|t| t.id);
                let second = self.windows[wi]
                    .tabs
                    .iter()
                    .find(|t| tab_identity(t) == ws.split_second)
                    .map(|t| t.id);
                if let (Some(first), Some(second)) = (first, second) {
                    if first != second {
                        self.windows[wi].split = Some((first, second));
                    }
                }
            }
            // nihil starts on the start page; files being opened become the active tabs.
            self.windows[wi].active = ws.active_tab.min(self.windows[wi].tabs.len().max(1) - 1);
            if !opening_files {
                self.show_home(wi);
            }
            ui::show_window(self.windows[wi].hwnd, ws);
        }
        if !unreadable.is_empty() {
            dialogs::warn(self.windows[0].hwnd, &format!(
                "These notes could not be opened. They are still in the session folder's \"open\" folder, untouched:\n\n{}",
                unreadable.join("\n")
            ));
        }
        self.index_dirty = true;
    }

    // ---- tabs ---------------------------------------------------------------------------------

    pub fn new_note(&mut self, wi: usize) {
        let mut t = self.alloc_tab();
        let (enc, eol) = self.new_note_encoding();
        t.encoding = enc;
        t.line_ending = eol;
        if self.read_only {
            dialogs::warn(
                self.windows[wi].hwnd,
                "The session folder is not available, so new notes cannot be created.",
            );
            return;
        }
        match self.session.create_note() {
            Ok(p) => t.file = Some(p),
            Err(e) => {
                dialogs::warn(
                    self.windows[wi].hwnd,
                    &format!("Could not create a note in the session folder:\n{e}"),
                );
                return;
            }
        }
        t.view = self.default_view(&t);
        t.word_wrap = self.settings.editor.word_wrap;
        let w = &mut self.windows[wi];
        let at = if w.tabs.is_empty() { 0 } else { w.active + 1 };
        w.tabs.insert(at, t);
        self.activate(wi, at);
        let title = self.windows[wi].ui.title;
        unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(title);
        }
        send(title, 0x00B1, 0, -1);
        self.index_dirty = true;
    }

    /// Opens files from Explorer, the command line, the open dialog or a drop.
    pub fn open_paths(&mut self, wi: usize, paths: &[PathBuf]) {
        for p in paths {
            self.open_path(wi, p);
        }
    }

    pub fn open_path(&mut self, wi: usize, path: &Path) {
        let path = std::fs::canonicalize(path)
            .map(strip_verbatim)
            .unwrap_or_else(|_| path.to_path_buf());
        // Already open: bring that tab forward (README section 4).
        if let Some((w2, t2)) = self.find_tab_by_path(&path) {
            self.activate(w2, t2);
            ui::bring_to_front(self.windows[w2].hwnd);
            return;
        }
        // A note in the session folder itself.
        if self.session.is_in_shut(&path) {
            self.reopen_note(wi, &path);
            return;
        }
        if self.session.is_in_open(&path) {
            let mut t = self.alloc_tab();
            t.file = Some(path.clone());
            t.view = self.default_view(&t);
            t.word_wrap = self.settings.editor.word_wrap;
            self.insert_tab(wi, t);
            return;
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let hwnd = self.windows[wi].hwnd;
        let mut large = false;
        if size > self.settings.large_file_bytes() {
            let choice = dialogs::choose(
                hwnd,
                "nihil",
                &format!("{} is {}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), human_size(size)),
                &format!("nihil is not made for files over {} MB. It can open it anyway, without Markdown display or word wrap and without a working copy in the session folder, or Windows Notepad can open it instead.", self.settings.files.large_file_warning_mb),
                &[(1, "Open in nihil anyway"), (2, "Open in Windows Notepad")],
                false,
                0,
            );
            match choice {
                1 => large = true,
                2 => {
                    shell_open("notepad.exe", Some(&format!("\"{}\"", path.display())));
                    return;
                }
                _ => return,
            }
        }
        let bytes = match read_with_retry(&path) {
            Ok(b) => b,
            Err(e) => {
                dialogs::warn(hwnd, &format!("Could not open {}:\n{e}", path.display()));
                return;
            }
        };
        let mut t = self.alloc_tab();
        t.original = Some(path.clone());
        t.original_mtime = mtime(&path);
        t.large = large;
        if !large {
            if self.read_only {
                dialogs::warn(
                    hwnd,
                    "The session folder is not available, so files cannot be opened until it is.",
                );
                return;
            }
            match self.session.create_working_copy(&path, &bytes) {
                Ok(wc) => {
                    self.writer.note_read(&wc, Some(&bytes), mtime(&wc));
                    t.file = Some(wc);
                }
                Err(e) => {
                    dialogs::warn(
                        hwnd,
                        &format!("Could not make a working copy in the session folder:\n{e}"),
                    );
                    return;
                }
            }
        }
        t.view = self.default_view(&t);
        t.word_wrap = self.settings.editor.word_wrap && !large;
        self.insert_tab(wi, t);
    }

    fn insert_tab(&mut self, wi: usize, t: Tab) {
        let w = &mut self.windows[wi];
        let at = if w.tabs.is_empty() { 0 } else { w.active + 1 };
        w.tabs.insert(at, t);
        self.activate(wi, at);
        ui::bring_to_front(self.windows[wi].hwnd);
        self.index_dirty = true;
    }

    fn reopen_note(&mut self, wi: usize, shut_path: &Path) {
        if self.read_only {
            return;
        }
        match self.session.reopen(shut_path) {
            Ok(p) => {
                let name = shut_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.index.recently_shut.retain(|n| *n != name);
                let mut t = self.alloc_tab();
                if let Some(pos) = self
                    .index
                    .unsaved_originals
                    .iter()
                    .position(|u| u.file == name)
                {
                    let u = self.index.unsaved_originals.remove(pos);
                    t.original = Some(PathBuf::from(u.original));
                    t.original_unsaved = true;
                }
                t.file = Some(p);
                t.view = self.default_view(&t);
                t.word_wrap = self.settings.editor.word_wrap;
                self.insert_tab(wi, t);
            }
            Err(e) => dialogs::warn(
                self.windows[wi].hwnd,
                &format!("Could not reopen {}:\n{e}", shut_path.display()),
            ),
        }
    }

    pub fn reopen_closed(&mut self, wi: usize) {
        while let Some(name) = self.index.recently_shut.pop() {
            let p = self.session.shut_dir().join(&name);
            if p.exists() {
                self.reopen_note(wi, &p);
                return;
            }
        }
        self.set_status(wi, "No shut note to reopen");
    }

    /// Loads a tab's text the first time it is shown (README 5.6: only the active tab is
    /// read at start).
    fn ensure_loaded(&mut self, wi: usize, ti: usize) {
        if self.windows[wi].tabs[ti].editor.is_some() {
            return;
        }
        let hwnd = self.windows[wi].hwnd;
        let ed = Editor::create(hwnd, 0);
        ui::subclass_editor(ed.hwnd);
        let t = &mut self.windows[wi].tabs[ti];
        // Prefer the original when it has no unsaved changes, so a file changed while
        // nihil was closed opens as it is now.
        let source = if t.large
            || (t.original.is_some()
                && !t.original_unsaved
                && t.original.as_ref().is_some_and(|o| o.exists()))
        {
            t.original.clone()
        } else {
            t.file.clone()
        };
        let modified = source.as_deref().and_then(mtime);
        let read = source.as_ref().map(|p| read_with_retry(p));
        // From here on, a change to the note's file by another program is noticed.
        if let (Some(r), Some(f)) = (&read, &t.file) {
            if source.as_ref() == Some(f) {
                self.writer.note_read(f, r.as_deref().ok(), modified);
            }
        }
        let decoded = match read {
            Some(Ok(b)) => textfile::decode(&b),
            Some(Err(_)) if t.file.as_ref().is_some_and(|f| !f.exists()) => textfile::decode(b""),
            Some(Err(e)) => {
                t.notice = Some(format!("Could not read the file: {e}"));
                textfile::decode(b"")
            }
            None => textfile::decode(b""),
        };
        if let Some(o) = &t.original {
            t.original_mtime = mtime(o);
            t.original_missing = !o.exists();
        }
        t.encoding = decoded.encoding;
        if let Some(eol) = decoded.line_ending {
            t.line_ending = eol;
        } else if t.original.is_none() {
            t.line_ending = LineEnding::from_setting(&self.settings.files.new_note_line_ending)
                .unwrap_or(LineEnding::Crlf);
        }
        if decoded.mixed_line_endings {
            t.notice = Some(format!(
                "This file mixes line-ending styles. It will be saved with {} throughout.",
                t.line_ending.label()
            ));
        }
        if decoded.undetected_encoding {
            t.notice = Some("This file's encoding could not be detected. It is shown as UTF-8, and saving will write UTF-8.".into());
            dialogs::warn(hwnd, &format!(
                "The encoding of {} could not be detected.\n\nIt is shown as UTF-8; characters that are not valid UTF-8 appear as \u{FFFD}. Saving will write UTF-8, so those characters would change. Nothing is written until you edit or save.",
                t.shown_path().map(|p| p.display().to_string()).unwrap_or_default()
            ));
        }
        ed.set_text(&decoded.text);
        // Bring the working copy up to date with the original.
        if let (Some(f), Some(src)) = (&t.file, &source) {
            if src != f && !self.read_only {
                if let Ok(bytes) = read_with_retry(src) {
                    let modified = mtime(f);
                    if std::fs::read(f).ok().as_deref() != Some(bytes.as_slice()) {
                        self.writer.write(f.clone(), bytes);
                    } else {
                        self.writer.note_read(f, Some(&bytes), modified);
                    }
                }
            }
        }
        t.text = decoded.text;
        t.styled = None;
        t.count = None;
        t.line_count = t.text.matches('\n').count() + 1;
        t.editor = Some(ed);
        let caret = t.caret.min(ed.len());
        let scroll = t.scroll_line;
        self.apply_editor_settings(wi, ti);
        self.render_now(wi, ti);
        ed.set_selection(caret, caret);
        ed.scroll_to_line(scroll);
        if self.read_only {
            ed.set_read_only(true);
        }
    }

    pub fn apply_editor_settings(&mut self, wi: usize, ti: usize) {
        let pal = self.palette;
        let t = &self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        ed.set_background(pal.background);
        ed.set_word_wrap(t.word_wrap);
        ed.set_zoom(t.zoom);
        ui::layout(wi);
    }

    pub fn activate(&mut self, wi: usize, ti: usize) {
        if ti >= self.windows[wi].tabs.len() {
            return;
        }
        let prev = self.windows[wi].active;
        if self.windows[wi].home {
            self.windows[wi].home = false;
            show(self.windows[wi].ui.home, false);
        }
        if prev != ti {
            if let Some(t) = self.windows[wi].tabs.get(prev) {
                if let Some(ed) = t.editor {
                    show(ed.hwnd, false);
                }
            }
            // Switching tabs forces a write (README 5.2).
            self.write_tab(wi, prev);
        }
        self.windows[wi].active = ti;
        self.ensure_loaded(wi, ti);
        let pair = self
            .split_indices(wi)
            .filter(|(first, second)| ti == *first || ti == *second);
        if let Some((first, second)) = pair {
            self.ensure_loaded(wi, first);
            self.ensure_loaded(wi, second);
        }
        for (i, t) in self.windows[wi].tabs.iter().enumerate() {
            if let Some(ed) = t.editor {
                let visible = pair.is_some_and(|(first, second)| i == first || i == second)
                    || (pair.is_none() && i == ti);
                show(ed.hwnd, visible);
            }
        }
        ui::refresh_tabs(wi);
        ui::sync_title(wi, true);
        ui::layout(wi);
        if let Some(ed) = self.windows[wi].tabs[ti].editor {
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(ed.hwnd) };
        }
        self.update_status(wi);
        self.index_dirty = true;
    }

    pub fn active_editor(&self, wi: usize) -> Option<Editor> {
        if self.windows[wi].home {
            return None;
        }
        self.windows[wi]
            .tabs
            .get(self.windows[wi].active)
            .and_then(|t| t.editor)
    }

    /// Closing a tab moves its file to `shut`; nothing asks, because nothing is lost
    /// (README 5.1). Closing the last tab shows the start page.
    pub fn close_tab(&mut self, wi: usize, ti: usize) {
        self.remove_tab(wi, ti, true);
    }

    /// Takes a tab away without moving its file, which is about to be deleted.
    pub fn discard_tab(&mut self, wi: usize, ti: usize) {
        self.remove_tab(wi, ti, false);
    }

    /// Sends a tab's file in `open` to the Windows Recycle Bin, with no question (the start
    /// page's delete, which is for good, asks). For a file from elsewhere only nihil's working
    /// copy goes; the original is never touched.
    pub fn trash_note(&mut self, wi: usize, ti: usize) {
        if self.read_only || ti >= self.windows[wi].tabs.len() {
            return;
        }
        let file = self.windows[wi].tabs[ti].file.clone();
        self.discard_tab(wi, ti);
        // Only ever a file inside the session folder.
        if let Some(f) = file.filter(|f| f.starts_with(&self.session.root)) {
            let hwnd = self
                .windows
                .get(wi)
                .map(|w| w.hwnd)
                .unwrap_or(std::ptr::null_mut());
            match recycle(hwnd, &f) {
                Ok(()) => {
                    let _ = std::fs::remove_file(session::temp_path(&f));
                    if let Some(name) = f.file_name().map(|n| n.to_string_lossy().into_owned()) {
                        if wi < self.windows.len() {
                            self.set_status(
                                wi,
                                &format!("{} is in the Recycle Bin", session::tab_label(&name)),
                            );
                        }
                    }
                }
                Err(e) => {
                    if f.exists() {
                        dialogs::warn(
                            hwnd,
                            &format!(
                                "Could not move {} to the Recycle Bin ({e}). It is still in the session folder and comes back as a tab at the next start.",
                                f.display()
                            ),
                        );
                    }
                }
            }
        }
    }

    fn remove_tab(&mut self, wi: usize, ti: usize, shut: bool) {
        if ti >= self.windows[wi].tabs.len() {
            return;
        }
        let removed_id = self.windows[wi].tabs[ti].id;
        if self.windows[wi]
            .split
            .is_some_and(|(first, second)| first == removed_id || second == removed_id)
        {
            self.windows[wi].split = None;
        }
        if shut {
            self.write_tab_now(wi, ti);
        } else {
            self.write_tab(wi, ti);
            self.writer.flush();
        }
        let mut t = self.windows[wi].tabs.remove(ti);
        if let Some(mut ed) = t.editor.take() {
            ed.destroy();
        }
        if let Some(f) = &t.file {
            if !shut {
                self.writer.forget(f);
            } else if !self.read_only {
                match self.session.shut(f) {
                    Ok(shut) => {
                        let name = shut
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        self.index.recently_shut.retain(|n| *n != name);
                        self.index.recently_shut.push(name.clone());
                        if self.index.recently_shut.len() > 200 {
                            self.index.recently_shut.remove(0);
                        }
                        if let (true, Some(o)) = (t.original_unsaved, &t.original) {
                            self.index.unsaved_originals.push(UnsavedOriginal {
                                file: name,
                                original: o.display().to_string(),
                            });
                        }
                        self.writer.forget(f);
                    }
                    Err(e) => dialogs::warn(
                        self.windows[wi].hwnd,
                        &format!("Could not move {} to shut:\n{e}", f.display()),
                    ),
                }
            }
        }
        self.index_dirty = true;
        let w = &mut self.windows[wi];
        let was_active = w.active == ti;
        if w.active > ti {
            w.active -= 1;
        }
        if w.tabs.is_empty() || w.home {
            w.active = w.active.min(w.tabs.len().max(1) - 1);
            self.show_home(wi);
            return;
        }
        let w = &mut self.windows[wi];
        let next = w.active.min(w.tabs.len() - 1);
        if was_active {
            w.active = usize::MAX; // force a full switch
        }
        self.activate(wi, next);
    }

    /// Shows the start page in place of the active tab.
    pub fn show_home(&mut self, wi: usize) {
        if !self.windows[wi].home {
            self.windows[wi].ui.home_state.shut_shown = false;
        }
        let ti = self.windows[wi].active;
        if ti < self.windows[wi].tabs.len() {
            self.write_tab(wi, ti);
        }
        let w = &mut self.windows[wi];
        w.home = true;
        for t in &w.tabs {
            if let Some(ed) = t.editor {
                show(ed.hwnd, false);
            }
        }
        if w.find_visible {
            ui::hide_find(wi);
        }
        let w = &mut self.windows[wi];
        w.results_visible = false;
        let home = w.ui.home;
        crate::home::refresh(wi);
        ui::refresh_tabs(wi);
        show(home, true);
        unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(home) };
        self.update_status(wi);
        self.index_dirty = true;
    }

    /// Renames the tab's note to what was typed over its title. Returns why not, if not.
    pub fn rename_tab(&mut self, wi: usize, ti: usize, typed: &str) -> Result<(), String> {
        let Some(t) = self.windows[wi].tabs.get(ti) else {
            return Ok(());
        };
        if t.original.is_some() || self.read_only {
            return Ok(());
        }
        self.write_tab_now(wi, ti);
        let Some(f) = self.windows[wi].tabs[ti].file.clone() else {
            return Ok(());
        };
        if self.writer.failed(&f) {
            return Err("its text could not be saved yet".into());
        }
        let newp = self.session.rename_note(&f, typed)?;
        if newp != f {
            self.writer.renamed(&f, &newp);
            self.windows[wi].tabs[ti].file = Some(newp);
            ui::refresh_tabs(wi);
            self.index_dirty = true;
        }
        Ok(())
    }

    /// Closing one of several windows shuts its tabs. Closing the last window ends the
    /// session, which comes back whole at the next start.
    pub fn close_window(&mut self, wi: usize) {
        if self.windows.len() <= 1 {
            self.exit();
            return;
        }
        while !self.windows[wi].tabs.is_empty() {
            let n = self.windows[wi].tabs.len();
            self.write_tab_now(wi, n - 1);
            let mut t = self.windows[wi].tabs.pop().unwrap();
            if let Some(mut ed) = t.editor.take() {
                ed.destroy();
            }
            if let (Some(f), false) = (&t.file, self.read_only) {
                if let Ok(shut) = self.session.shut(f) {
                    let name = shut
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.index.recently_shut.push(name.clone());
                    if let (true, Some(o)) = (t.original_unsaved, &t.original) {
                        self.index.unsaved_originals.push(UnsavedOriginal {
                            file: name,
                            original: o.display().to_string(),
                        });
                    }
                }
            }
        }
        let w = self.windows.remove(wi);
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(w.hwnd) };
        self.last_window = self.windows[0].id;
        self.index_dirty = true;
        self.save_index();
    }

    /// Ends the session: everything is written, and every window's tabs come back next time.
    pub fn exit(&mut self) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        self.write_everything_now();
        self.save_index();
        self.writer.flush();
        let hwnds: Vec<HWND> = self.windows.iter().map(|w| w.hwnd).collect();
        for h in hwnds {
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(h) };
        }
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0) };
    }

    pub fn move_tab(&mut self, wi: usize, from: usize, to: usize) {
        let w = &mut self.windows[wi];
        if from >= w.tabs.len() || to >= w.tabs.len() || from == to {
            return;
        }
        let t = w.tabs.remove(from);
        w.tabs.insert(to, t);
        w.active = to;
        ui::refresh_tabs(wi);
        self.index_dirty = true;
    }

    pub fn move_tab_to_new_window(&mut self, wi: usize) {
        let ti = self.windows[wi].active;
        self.transfer_tab_to_new_window(wi, ti, false);
    }

    /// A dragged tab can be detached even when it is the window's only tab.
    pub fn drag_tab_to_new_window(&mut self, wi: usize, ti: usize) {
        self.transfer_tab_to_new_window(wi, ti, true);
    }

    fn transfer_tab_to_new_window(&mut self, wi: usize, ti: usize, allow_last: bool) {
        if ti >= self.windows[wi].tabs.len() {
            return;
        }
        if !allow_last && self.windows[wi].tabs.len() < 2 {
            self.set_status(wi, "This is the window's only tab");
            return;
        }
        self.write_tab_now(wi, ti);
        let moved_id = self.windows[wi].tabs[ti].id;
        if self.windows[wi]
            .split
            .is_some_and(|(first, second)| first == moved_id || second == moved_id)
        {
            self.windows[wi].split = None;
        }
        let mut t = self.windows[wi].tabs.remove(ti);
        if let Some(mut ed) = t.editor.take() {
            ed.destroy();
        }
        if self.windows[wi].tabs.is_empty() {
            self.windows[wi].active = 0;
            self.show_home(wi);
        } else {
            self.windows[wi].active = usize::MAX;
            let next = ti.min(self.windows[wi].tabs.len() - 1);
            self.activate(wi, next);
        }
        let nw = self.open_window(None);
        self.windows[nw].tabs.push(t);
        self.activate(nw, 0);
        let ws = WindowState::default();
        ui::show_window(self.windows[nw].hwnd, &ws);
        self.index_dirty = true;
    }

    /// Displays two tabs together. Their order determines the left and right panes.
    pub fn set_split(&mut self, wi: usize, first: u64, second: u64) {
        if first == second {
            return;
        }
        let Some(first_index) = self.windows[wi].tabs.iter().position(|t| t.id == first) else {
            return;
        };
        if !self.windows[wi].tabs.iter().any(|t| t.id == second) {
            return;
        }
        self.windows[wi].split = Some((first, second));
        self.activate(wi, first_index);
        self.index_dirty = true;
    }

    pub fn clear_split(&mut self, wi: usize) {
        if self.windows[wi].split.take().is_some() {
            self.activate(wi, self.windows[wi].active);
            self.index_dirty = true;
        }
    }

    pub fn split_indices(&self, wi: usize) -> Option<(usize, usize)> {
        let (first, second) = self.windows.get(wi)?.split?;
        let tabs = &self.windows[wi].tabs;
        Some((
            tabs.iter().position(|t| t.id == first)?,
            tabs.iter().position(|t| t.id == second)?,
        ))
    }

    // ---- editing events -------------------------------------------------------------------------

    pub fn on_change(&mut self, wi: usize, ti: usize) {
        let now = Instant::now();
        let settings_reveal = self.settings.markdown.reveal_marks_on_current_line;
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        if t.large {
            // Large files: no copy of the text per keystroke, no folds, no Markdown.
            if !t.original_unsaved {
                t.original_unsaved = true;
                ui::refresh_tabs(wi);
            }
            self.update_status(wi);
            return;
        }
        let text = ed.text();
        let new_lines = text.matches('\n').count() + 1;
        // Keep folds on the right headings when lines are added or removed above them.
        if new_lines != t.line_count {
            let delta = new_lines as isize - t.line_count as isize;
            let at = t.caret_line;
            for f in t.folded.iter_mut() {
                if *f > at {
                    *f = (*f as isize + delta).max(0) as usize;
                }
            }
            t.line_count = new_lines;
        }
        t.follow_edit(text);
        t.count_due = true;
        let new_len = ed.len();
        markdown::shift_marks(&mut t.fold_marks, t.text_len, new_len, ed.selection().1);
        t.text_len = new_len;
        if t.file.is_some() {
            t.pending_write = true;
            t.first_pending.get_or_insert(now);
        }
        t.last_edit = Some(now);
        if t.original.is_some() && !t.original_unsaved {
            t.original_unsaved = true;
            ui::refresh_tabs(wi);
        }
        if t.view == View::Formatted {
            t.render_due =
                Some(now + Duration::from_millis(if settings_reveal { 120 } else { 60 }));
        }
        // Editing a folded heading unfolds its section (README 7.4).
        let line = t.caret_line;
        if t.folded.contains(&line) {
            t.folded.retain(|l| *l != line);
            t.render_due = Some(now);
        }
        self.update_status(wi);
    }

    pub fn set_composing(&mut self, editor: HWND, on: bool) {
        if let Some((wi, ti)) = self.find_editor(editor) {
            self.windows[wi].tabs[ti].composing = on;
            self.windows[wi].tabs[ti].check_text = true;
        }
    }

    pub fn on_composition(&mut self, editor: HWND) {
        if let Some((wi, ti)) = self.find_editor(editor) {
            self.windows[wi].tabs[ti].check_text = true;
        }
    }

    /// Notices text from an input method that came without a change notification, so that it
    /// is saved like any other edit.
    fn catch_up(&mut self, wi: usize, ti: usize) {
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        if !t.check_text {
            return;
        }
        // Until the syllable is finished it can change again.
        t.check_text = t.composing || ed.has_composition_string();
        if !t.large && ed.text() != t.text {
            self.on_change(wi, ti);
        }
    }

    pub fn on_selection_change(&mut self, wi: usize, ti: usize) {
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        let (s, _) = ed.selection();
        let line = ed.line_from_char(s);
        t.caret = s;
        t.caret_line = line;
        if t.view == View::Formatted
            && self.settings.markdown.reveal_marks_on_current_line
            && t.reveal_line != Some(line)
        {
            t.render_due.get_or_insert(Instant::now());
        }
        self.index_dirty = true;
        self.update_status(wi);
    }

    pub fn render_now(&mut self, wi: usize, ti: usize) {
        let pal = self.palette;
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        // Restyling selects each part of the note in turn, so a syllable finished during it
        // would replace what is selected.
        if t.composing || ed.has_composition_string() {
            ed.finish_composition();
        }
        self.catch_up(wi, ti);
        let s = &self.settings;
        let t = &mut self.windows[wi].tabs[ti];
        t.render_due = None;
        if t.text.len() != 0 || ed.len() != 0 {
            t.follow_edit(ed.text());
        }
        t.doc = if t.view == View::Formatted && !t.large {
            Some(markdown::parse(&t.text))
        } else {
            None
        };
        let pos = Positions::new(&t.text);
        let caret_byte = pos.byte(ed.selection().0);
        let line_start = t.text[..caret_byte].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let line_end = t.text[caret_byte..]
            .find('\n')
            .map(|i| caret_byte + i)
            .unwrap_or(t.text.len());
        t.reveal_line = Some(ed.line_from_char(ed.selection().0));
        let folds = fold_ranges(t.doc.as_ref(), &t.folded);
        t.text_len = pos.0.len_utf16();
        t.fold_marks = fold_marks(t.doc.as_ref(), &t.folded, &folds, &pos);
        let input = RenderInput {
            text: &t.text,
            doc: t.doc.as_ref(),
            view: t.view,
            reveal: Some((line_start, line_end)),
            folds: &folds,
        };
        let worked = render::render(&ed, &input, s, &pal, &mut t.styled);
        if worked {
            self.check_styled_text(wi, ti);
        }
    }

    /// Styling never changes text. If something else did meanwhile, puts it back.
    fn check_styled_text(&mut self, wi: usize, ti: usize) {
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        if ed.text() != t.text {
            crate::crash::note("the text changed while it was being restyled; put back");
            ed.set_text(&t.text);
            t.styled = None;
            let caret = t.caret.min(ed.len());
            ed.set_selection(caret, caret);
            t.render_due = Some(Instant::now());
        }
    }

    /// Gives newly typed 한글 the note's font, once the person has stopped typing for a while.
    fn reset_fonts(&mut self, wi: usize, ti: usize) {
        let t = &mut self.windows[wi].tabs[ti];
        let (Some(ed), Some(styled)) = (t.editor, &mut t.styled) else {
            return;
        };
        render::reset_fonts(&ed, styled, &self.settings);
        self.check_styled_text(wi, ti);
    }

    // ---- writing ------------------------------------------------------------------------------

    /// Queues a write of the tab's note if it has changes.
    pub fn write_tab(&mut self, wi: usize, ti: usize) {
        if self.read_only {
            return;
        }
        if ti >= self.windows[wi].tabs.len() {
            return;
        }
        self.catch_up(wi, ti);
        let t = &mut self.windows[wi].tabs[ti];
        if !t.pending_write {
            return;
        }
        let (Some(f), Some(ed)) = (t.file.clone(), t.editor) else {
            return;
        };
        let text = ed.text();
        let bytes = textfile::encode(&text, t.encoding, t.line_ending);
        t.pending_write = false;
        t.first_pending = None;
        self.writer.write(f.clone(), bytes);
        // Give a new note its words, once its first line is written (README 5.1).
        if t.original.is_none()
            && session::is_unnamed(&f.file_name().unwrap_or_default().to_string_lossy())
            && text.lines().any(|l| !l.trim().is_empty())
        {
            self.writer.flush();
            if self.writer.failed(&f) {
                return;
            }
            match self
                .session
                .name_if_unnamed(&f, &text, self.settings.session.note_name_length)
            {
                Ok(Some(newp)) => {
                    self.writer.renamed(&f, &newp);
                    self.windows[wi].tabs[ti].file = Some(newp);
                    ui::refresh_tabs(wi);
                    ui::sync_title(wi, true);
                    self.index_dirty = true;
                }
                Ok(None) => {}
                Err(e) => self.set_status(wi, &format!("Could not name the note: {e}")),
            }
        }
    }

    /// Writes now and waits for it to reach the disk.
    pub fn write_tab_now(&mut self, wi: usize, ti: usize) {
        self.write_tab(wi, ti);
        self.writer.flush();
        self.keep_both_versions();
    }

    /// For notes another program changed, when there is no time to ask: the tab's text goes
    /// to a new file in `open`, which the tab holds from then on. The other version keeps
    /// the note's name, and is a tab of its own at the next start.
    fn keep_both_versions(&mut self) {
        for path in self.writer.take_conflicts() {
            for wi in 0..self.windows.len() {
                for ti in 0..self.windows[wi].tabs.len() {
                    if self.windows[wi].tabs[ti].file.as_ref() == Some(&path) {
                        self.keep_tab_version_aside(wi, ti);
                    }
                }
            }
        }
    }

    fn keep_tab_version_aside(&mut self, wi: usize, ti: usize) {
        let t = &mut self.windows[wi].tabs[ti];
        let (Some(f), Some(ed)) = (t.file.clone(), t.editor) else {
            return;
        };
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = session::split_ext(&name);
        let aside = self
            .session
            .unique_name(&format!("{stem} (this tab's version)"), ext, None);
        let aside = f.with_file_name(aside);
        t.file = Some(aside.clone());
        t.pending_write = false;
        t.first_pending = None;
        let bytes = textfile::encode(&ed.text(), t.encoding, t.line_ending);
        self.writer.forget(&f);
        self.writer.write(aside, bytes);
        self.writer.flush();
        ui::refresh_tabs(wi);
        ui::sync_title(wi, true);
        self.index_dirty = true;
        self.set_status(
            wi,
            &format!(
                "{name} was changed by another program. Both versions are in the session folder."
            ),
        );
    }

    pub fn write_everything_now(&mut self) {
        for wi in 0..self.windows.len() {
            for ti in 0..self.windows[wi].tabs.len() {
                self.write_tab(wi, ti);
            }
        }
        self.writer.flush();
        self.keep_both_versions();
    }

    pub fn save_index(&mut self) {
        if self.read_only {
            return;
        }
        let mut idx = Index {
            recently_shut: self.index.recently_shut.clone(),
            unsaved_originals: self.index.unsaved_originals.clone(),
            find: self.index.find,
            ..Default::default()
        };
        for w in &self.windows {
            let p = ui::placement(w.hwnd);
            let (split_first, split_second) = w
                .split
                .and_then(|(first, second)| {
                    let first = w.tabs.iter().find(|t| t.id == first)?;
                    let second = w.tabs.iter().find(|t| t.id == second)?;
                    Some((tab_identity(first), tab_identity(second)))
                })
                .unwrap_or_default();
            idx.windows.push(WindowState {
                id: w.id,
                active_tab: w.active.min(w.tabs.len().saturating_sub(1)),
                split_first,
                split_second,
                ..p
            });
            for t in &w.tabs {
                let (caret, scroll) = match t.editor {
                    Some(ed) => (ed.selection().0, ed.first_visible_line()),
                    None => (t.caret, t.scroll_line),
                };
                idx.tabs.push(TabState {
                    window: w.id,
                    file: t
                        .file
                        .as_ref()
                        .and_then(|f| f.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    original: t
                        .original
                        .as_ref()
                        .map(|o| o.display().to_string())
                        .unwrap_or_default(),
                    original_unsaved: t.original_unsaved,
                    caret,
                    scroll_line: scroll,
                    folded: t.folded.clone(),
                    view: t.view.as_str().into(),
                });
            }
        }
        let text = idx.to_text();
        if text != self.last_index {
            self.writer
                .write_own(self.session.index_path(), text.clone().into_bytes());
            self.last_index = text;
        }
        self.index_dirty = false;
        self.last_index_write = Instant::now();
    }

    /// Ctrl+S (README 5.1 and 5.5).
    pub fn save(&mut self, wi: usize) {
        let ti = self.windows[wi].active;
        let Some(t) = self.windows[wi].tabs.get(ti) else {
            return;
        };
        let Some(ed) = t.editor else { return };
        if t.original.is_none() {
            // A note: write it now. Its name is changed by typing over the title.
            if self.read_only {
                return;
            }
            let _ = ed;
            self.windows[wi].tabs[ti].pending_write = true;
            self.write_tab(wi, ti);
            self.writer.flush();
            let saved = self.windows[wi].tabs[ti]
                .file
                .as_ref()
                .is_some_and(|f| !self.writer.failed(f));
            if saved {
                self.set_status(wi, "Saved");
            } else {
                self.report_writes();
            }
            return;
        }
        let original = t.original.clone().unwrap();
        let reachable = original.parent().is_some_and(|p| p.exists());
        if !reachable || self.windows[wi].tabs[ti].original_missing && !original.exists() {
            let msg = if reachable {
                "The file was moved, renamed or deleted."
            } else {
                "The file's folder or drive is not available."
            };
            let c = dialogs::choose(
                self.windows[wi].hwnd,
                "nihil",
                "Save where?",
                &format!(
                    "{msg}\n{}\n\nThe tab still holds all of its text.",
                    original.display()
                ),
                &[(1, "Save somewhere else…"), (2, "Try again")],
                false,
                0,
            );
            match c {
                1 => return self.save_as(wi),
                2 => {
                    self.windows[wi].tabs[ti].original_missing = false;
                    if original.parent().is_some_and(|p| p.exists()) {
                        return self.save(wi);
                    }
                    return;
                }
                _ => return,
            }
        }
        self.save_original_to(wi, ti, &original);
    }

    fn save_original_to(&mut self, wi: usize, ti: usize, target: &Path) {
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        let text = ed.text();
        let bytes = textfile::encode(&text, t.encoding, t.line_ending);
        match session::atomic_write(target, &bytes) {
            Ok(()) => {
                t.original = Some(target.to_path_buf());
                t.original_unsaved = false;
                t.original_missing = false;
                t.original_mtime = mtime(target);
                t.pending_write = t.file.is_some();
                self.write_tab(wi, ti);
                ui::refresh_tabs(wi);
                self.set_status(wi, "Saved");
                self.index_dirty = true;
                if same_path(target, &self.settings_path) {
                    self.reload_settings(wi);
                }
            }
            Err(e) => dialogs::warn(
                self.windows[wi].hwnd,
                &format!("Could not save {}:\n{e}", target.display()),
            ),
        }
    }

    pub fn save_as(&mut self, wi: usize) {
        let ti = self.windows[wi].active;
        let Some(t) = self.windows[wi].tabs.get(ti) else {
            return;
        };
        let suggested = match (&t.original, &t.file) {
            (Some(o), _) => o.display().to_string(),
            (None, Some(f)) => {
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let label = session::tab_label(&name);
                label
            }
            _ => String::new(),
        };
        let md = t.is_markdown_file(&self.settings) || t.original.is_none();
        let Some(path) = dialogs::save_file(self.windows[wi].hwnd, &suggested, md) else {
            return;
        };
        // The tab now belongs to the new file; its note stays in `open` as the working copy.
        self.save_original_to(wi, ti, &path);
    }

    pub fn save_all(&mut self, wi: usize) {
        for w in 0..self.windows.len() {
            for ti in 0..self.windows[w].tabs.len() {
                let t = &self.windows[w].tabs[ti];
                if t.original_unsaved && t.editor.is_some() {
                    if let Some(o) = t.original.clone() {
                        if o.parent().is_some_and(|p| p.exists()) {
                            self.save_original_to(w, ti, &o);
                        }
                    }
                }
            }
        }
        self.write_everything_now();
        self.set_status(wi, "Everything is saved");
    }

    // ---- the timer ------------------------------------------------------------------------------

    /// Runs every few hundred milliseconds: autosave, delayed rendering, error reports,
    /// files changed on disk, and the index.
    pub fn tick(&mut self) {
        if self.exiting {
            return;
        }
        let now = Instant::now();
        let pause = Duration::from_millis(self.settings.session.autosave_pause_ms);
        let max = Duration::from_millis(self.settings.session.autosave_max_interval_ms);
        for wi in 0..self.windows.len() {
            for ti in 0..self.windows[wi].tabs.len() {
                self.catch_up(wi, ti);
                let t = &mut self.windows[wi].tabs[ti];
                if t.count_due {
                    t.count_due = false;
                    t.count = None;
                    if ti == self.windows[wi].active {
                        self.update_status(wi);
                    }
                }
                let t = &self.windows[wi].tabs[ti];
                // A syllable being composed is left alone; styling waits until it is done.
                let composing = t.composing || t.editor.is_some_and(|e| e.has_composition_string());
                if t.render_due.is_some_and(|d| d <= now) && !composing {
                    self.render_now(wi, ti);
                }
                let t = &self.windows[wi].tabs[ti];
                if t.styled.as_ref().is_some_and(|st| st.fonts_due)
                    // `text` is not kept up to date for large files.
                    && !t.large
                    // Putting a selection back loses which end the cursor is at.
                    && t.editor.is_some_and(|e| {
                        let (start, end) = e.selection();
                        start == end
                    })
                    && t.render_due.is_none()
                    && !composing
                    && t.last_edit
                        .is_none_or(|e| now - e >= Duration::from_millis(1500))
                {
                    self.reset_fonts(wi, ti);
                }
                let t = &self.windows[wi].tabs[ti];
                if t.pending_write {
                    let paused = t.last_edit.is_some_and(|e| now - e >= pause);
                    let too_long = t.first_pending.is_some_and(|f| now - f >= max);
                    if paused || too_long {
                        self.write_tab(wi, ti);
                    }
                }
            }
        }
        self.report_writes();
        if now - self.last_disk_check >= Duration::from_secs(2) {
            self.last_disk_check = now;
            self.check_disk();
        }
        if self.index_dirty && now - self.last_index_write >= Duration::from_secs(3) {
            self.save_index();
        }
    }

    /// Shows writes that failed, and asks about notes that another program changed.
    fn report_writes(&mut self) {
        let now = Instant::now();
        for (path, err) in self.writer.take_errors() {
            if path == self.session.index_path() {
                // Write it again next time, even if it is the same.
                self.last_index.clear();
                self.index_dirty = true;
            }
            if let Some(wi) = self.target_window() {
                self.set_status(
                    wi,
                    &format!(
                        "Could not write {}: {err}. nihil will try again.",
                        path.display()
                    ),
                );
                // Try again at the next pause.
                for w in self.windows.iter_mut() {
                    for t in w.tabs.iter_mut() {
                        if t.file.as_ref() == Some(&path) {
                            t.pending_write = true;
                            t.first_pending.get_or_insert(now);
                            t.last_edit = Some(now);
                        }
                    }
                }
            }
        }
        // One question at a time: while one is open, conflicts wait in the writer.
        if self.prompting {
            return;
        }
        for path in self.writer.take_conflicts() {
            let found = self.windows.iter().enumerate().find_map(|(wi, w)| {
                let ti = w.tabs.iter().position(|t| t.file.as_ref() == Some(&path))?;
                Some((wi, ti))
            });
            if let Some((wi, ti)) = found {
                self.windows[wi].tabs[ti].pending_write = true;
                self.on_changed_on_disk(wi, ti, &path, false);
            }
        }
    }

    /// Notices files changed by other programs (README 5.6).
    pub fn check_disk(&mut self) {
        if self.prompting {
            return;
        }
        for wi in 0..self.windows.len() {
            let ti = self.windows[wi].active;
            let Some(t) = self.windows[wi].tabs.get(ti) else {
                continue;
            };
            if t.editor.is_none() {
                continue;
            }
            // The original of a file from elsewhere.
            if let Some(o) = t.original.clone() {
                let now_m = mtime(&o);
                if now_m.is_none() {
                    if !t.original_missing && o.parent().is_some_and(|p| p.exists()) {
                        self.windows[wi].tabs[ti].original_missing = true;
                        self.set_status(wi, "The file was moved, renamed or deleted. The tab keeps its text; saving will ask where.");
                    }
                    continue;
                }
                if now_m != t.original_mtime {
                    self.windows[wi].tabs[ti].original_missing = false;
                    self.on_changed_on_disk(wi, ti, &o, true);
                    continue;
                }
            }
            // A note changed by another program (for example, synced from another computer).
            let t = &self.windows[wi].tabs[ti];
            if let (None, Some(f)) = (&t.original, t.file.clone()) {
                if self.writer.changed_outside(&f) {
                    self.on_changed_on_disk(wi, ti, &f, false);
                }
            }
        }
    }

    fn on_changed_on_disk(&mut self, wi: usize, ti: usize, path: &Path, is_original: bool) {
        let t = &self.windows[wi].tabs[ti];
        let has_changes = if is_original {
            t.original_unsaved
        } else {
            t.pending_write
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // A file that is suddenly empty may be half written, or damaged. The tab's text could
        // be the only copy left, so it is never thrown away unasked.
        let emptied = !t.text.is_empty() && std::fs::metadata(path).is_ok_and(|m| m.len() == 0);
        if !has_changes && !emptied {
            self.reload_from(wi, ti, path);
            self.set_status(
                wi,
                &format!("{name} was changed by another program and has been reloaded"),
            );
            return;
        }
        let id = t.id;
        self.prompting = true;
        let choice = dialogs::choose(
            self.windows[wi].hwnd,
            "nihil",
            &if emptied {
                format!("{name} was emptied by another program")
            } else {
                format!("{name} was changed by another program")
            },
            if emptied {
                "This tab still has its text. Nothing has been overwritten."
            } else {
                "This tab also has changes of its own. Nothing has been overwritten."
            },
            &[
                (1, "Keep this tab's version, replacing the other"),
                (2, "Reload, discarding this tab's changes"),
                (3, "Open the disk version in a new tab to compare"),
            ],
            true,
            1,
        );
        self.prompting = false;
        // Tabs may have been opened, moved or closed while the question was up.
        let Some((wi, ti)) = self.find_tab(id) else {
            return;
        };
        match choice {
            2 => {
                self.reload_from(wi, ti, path);
            }
            3 => {
                // The other version is only replaced once there is a copy of it.
                let copy = read_with_retry(path).and_then(|bytes| {
                    let p = self.session.create_note()?;
                    session::atomic_write(&p, &bytes)?;
                    Ok(p)
                });
                match copy {
                    Ok(p) => {
                        self.acknowledge_disk(wi, ti, path, is_original);
                        let mut t = self.alloc_tab();
                        t.file = Some(p);
                        t.view = self.default_view(&t);
                        self.insert_tab(wi, t);
                    }
                    Err(e) => dialogs::warn(
                        self.windows[wi].hwnd,
                        &format!("Could not open the disk version of {name}:\n{e}"),
                    ),
                }
            }
            1 => self.acknowledge_disk(wi, ti, path, is_original),
            // Cancelled: nothing is replaced.
            _ if is_original => self.acknowledge_disk(wi, ti, path, is_original),
            _ => self.keep_tab_version_aside(wi, ti),
        }
    }

    fn acknowledge_disk(&mut self, wi: usize, ti: usize, path: &Path, is_original: bool) {
        if let Some(t) = self.windows[wi].tabs.get_mut(ti) {
            if is_original {
                t.original_mtime = mtime(path);
            } else {
                let modified = mtime(path);
                if let Ok(bytes) = read_with_retry(path) {
                    self.writer.note_read(path, Some(&bytes), modified);
                }
                t.pending_write = true;
            }
        }
    }

    fn reload_from(&mut self, wi: usize, ti: usize, path: &Path) {
        let modified = mtime(path);
        let Ok(bytes) = read_with_retry(path) else {
            return;
        };
        let d = textfile::decode(&bytes);
        let t = &mut self.windows[wi].tabs[ti];
        let Some(ed) = t.editor else { return };
        ed.finish_composition();
        let sel = ed.selection();
        ed.set_text(&d.text);
        ed.set_selection(sel.0.min(ed.len()), sel.0.min(ed.len()));
        t.text = d.text;
        t.styled = None;
        t.count = None;
        t.encoding = d.encoding;
        if let Some(e) = d.line_ending {
            t.line_ending = e;
        }
        if t.original.as_deref() == Some(path) {
            t.original_mtime = mtime(path);
            t.original_unsaved = false;
            if let Some(f) = t.file.clone() {
                self.writer.write(f, bytes);
            }
        } else {
            self.writer.note_read(path, Some(&bytes), modified);
        }
        let t = &mut self.windows[wi].tabs[ti];
        t.pending_write = false;
        self.render_now(wi, ti);
        ui::refresh_tabs(wi);
    }

    // ---- settings ---------------------------------------------------------------------------------

    pub fn reload_settings(&mut self, wi: usize) {
        let text = match std::fs::read_to_string(&self.settings_path) {
            Ok(t) => t,
            Err(e) => {
                dialogs::warn(
                    self.windows[wi].hwnd,
                    &format!("Could not read the settings file:\n{e}"),
                );
                return;
            }
        };
        match Settings::parse(&text) {
            Ok(s) => {
                let (km, clashes) = s.keymap(Some(&self.keymap));
                let folder_changed = s.session.folder != self.settings.session.folder;
                self.settings = s;
                self.keymap = km;
                self.apply_settings_everywhere();
                let mut notes = Vec::new();
                if !clashes.is_empty() {
                    let list: Vec<String> = clashes
                        .iter()
                        .map(|c| format!("{}: {}", c.chord, c.names.join(" and ")))
                        .collect();
                    notes.push(format!("These shortcuts are given to more than one action. Each keeps its last working shortcut until this is fixed:\n{}", list.join("\n")));
                }
                if folder_changed {
                    notes.push("The new session folder is used from the next start. nihil does not move existing notes.".into());
                }
                if notes.is_empty() {
                    self.set_status(wi, "Settings applied");
                } else {
                    dialogs::info(
                        self.windows[wi].hwnd,
                        &format!("Settings applied.\n\n{}", notes.join("\n\n")),
                    );
                }
            }
            Err(problems) => {
                let list: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
                dialogs::warn(self.windows[wi].hwnd, &format!(
                    "The settings file has a mistake, so nihil is keeping the last working settings. Your edits are still in the file.\n\n{}",
                    list.join("\n")
                ));
            }
        }
    }

    pub fn apply_settings_everywhere(&mut self) {
        self.dark = is_dark(&self.settings);
        self.palette = Palette::from(if self.dark {
            &self.settings.theme.dark
        } else {
            &self.settings.theme.light
        });
        for wi in 0..self.windows.len() {
            ui::rebuild_menu(wi);
            ui::apply_theme(wi);
            for ti in 0..self.windows[wi].tabs.len() {
                if self.windows[wi].tabs[ti].editor.is_some() {
                    self.apply_editor_settings(wi, ti);
                    self.render_now(wi, ti);
                }
            }
            ui::layout(wi);
            self.update_status(wi);
        }
    }

    // ---- status bar -----------------------------------------------------------------------------

    pub fn set_status(&mut self, wi: usize, msg: &str) {
        if let Some(w) = self.windows.get_mut(wi) {
            w.status_message = msg.to_string();
        }
        self.update_status(wi);
    }

    pub fn update_status(&mut self, wi: usize) {
        if wi >= self.windows.len() {
            return;
        }
        let w = &self.windows[wi];
        if w.home {
            ui::set_status_parts(wi, &[]);
            return;
        }
        let Some(t) = w.tabs.get(w.active) else {
            return;
        };
        let Some(ed) = t.editor else { return };
        let (s, e) = ed.selection();
        let line = ed.line_from_char(s);
        let col = s - ed.line_index(line).unwrap_or(s) + 1;
        let mode = self.settings.status_bar.count.as_str();
        let count = match mode {
            "none" => String::new(),
            _ if t.large => "Count off for large files".to_string(),
            _ if s != e => {
                let pos = Positions::new(&t.text);
                let (a, b) = (pos.byte(s), pos.byte(e));
                format!("{} selected", count_text(t.text.get(a..b).unwrap_or(""), t.view, mode))
            }
            // Counting takes long in a long note, so while typing `tick` does it.
            _ => match &t.count {
                Some((view, m, n)) if *view == t.view && m == mode => n.clone(),
                _ => count_text(&t.text, t.view, mode),
            },
        };
        let fresh = (s == e && !t.large).then(|| (t.view, mode.to_string(), count.clone()));
        let message = if !w.status_message.is_empty() {
            w.status_message.clone()
        } else {
            t.notice.clone().unwrap_or_default()
        };
        let parts = [
            format!("Ln {}, Col {}", line + 1, col),
            count,
            t.view.label().to_string(),
            format!("{}%", t.zoom),
            t.line_ending.label().to_string(),
            t.encoding.label().to_string(),
            if self.read_only {
                format!("Read-only: session folder not available. {message}")
            } else {
                message
            },
        ];
        ui::set_status_parts(wi, &parts);
        let title = format!("{} - nihil", t.label());
        set_text(w.hwnd, &title);
        if fresh.is_some() {
            let active = self.windows[wi].active;
            self.windows[wi].tabs[active].count = fresh;
        }
    }

    // ---- actions --------------------------------------------------------------------------------------

    /// Commands may move the selection, so a syllable being composed is finished first.
    fn finish_composition(&mut self, wi: usize) {
        if let Some(ed) = self.active_editor(wi) {
            if ed.has_composition_string() {
                ed.finish_composition();
            }
        }
    }

    pub fn run_binding(&mut self, wi: usize, b: Binding) {
        self.finish_composition(wi);
        match b {
            Binding::Action(a) => self.run(wi, a),
            Binding::Style(i) => {
                if let Some(st) = self.settings.styles.get(i) {
                    let md = st.markdown.clone();
                    self.apply_edit(wi, |text, sel| edit::apply_style(text, sel, &md));
                }
            }
        }
    }

    pub fn run(&mut self, wi: usize, a: Action) {
        if wi >= self.windows.len() {
            return;
        }
        self.windows[wi].status_message.clear();
        self.finish_composition(wi);
        if self.windows[wi].home && a.needs_tab() {
            return;
        }
        let hwnd = self.windows[wi].hwnd;
        let ed = self.active_editor(wi);
        let ti = self.windows[wi].active;
        match a {
            Action::NewTab => self.new_note(wi),
            Action::NewWindow => {
                let nw = self.open_window(None);
                self.show_home(nw);
                ui::show_window(self.windows[nw].hwnd, &WindowState::default());
            }
            Action::Open => {
                let paths = dialogs::open_files(hwnd);
                self.open_paths(wi, &paths);
            }
            Action::Save => self.save(wi),
            Action::SaveAs => self.save_as(wi),
            Action::SaveAll => self.save_all(wi),
            Action::CloseTab => self.close_tab(wi, ti),
            Action::TrashNote => self.trash_note(wi, ti),
            Action::ReopenClosedTab => self.reopen_closed(wi),
            Action::CloseWindow => self.close_window(wi),
            Action::Exit => self.exit(),
            Action::NextTab => {
                let n = self.windows[wi].tabs.len();
                if n > 0 {
                    self.activate(wi, (ti + 1) % n);
                }
            }
            Action::PreviousTab => {
                let n = self.windows[wi].tabs.len();
                if n > 0 {
                    self.activate(wi, (ti + n - 1) % n);
                }
            }
            Action::MoveTabLeft => {
                if ti > 0 {
                    self.move_tab(wi, ti, ti - 1);
                }
            }
            Action::MoveTabRight => self.move_tab(wi, ti, ti + 1),
            Action::MoveTabToNewWindow => self.move_tab_to_new_window(wi),
            Action::ToggleSideBySide => {
                let active_id = self.windows[wi].tabs[ti].id;
                let is_paired = self.windows[wi]
                    .split
                    .is_some_and(|(first, second)| first == active_id || second == active_id);
                if is_paired {
                    self.clear_split(wi);
                } else if self.windows[wi].tabs.len() > 1 {
                    let next = (ti + 1) % self.windows[wi].tabs.len();
                    let other_id = self.windows[wi].tabs[next].id;
                    self.set_split(wi, active_id, other_id);
                } else {
                    self.set_status(wi, "Open another tab to show notes side by side");
                }
            }
            Action::SessionManager => {
                let w = &self.windows[wi];
                if w.home && !w.tabs.is_empty() {
                    self.activate(wi, w.active.min(w.tabs.len() - 1));
                } else {
                    self.show_home(wi);
                }
            }
            Action::OpenSessionFolder => shell_open(&self.session.root.display().to_string(), None),
            Action::Undo => {
                if let Some(e) = ed {
                    e.undo()
                }
            }
            Action::Redo => {
                if let Some(e) = ed {
                    e.redo()
                }
            }
            Action::Cut => {
                if let Some(e) = ed {
                    send(e.hwnd, 0x0300, 0, 0);
                }
            }
            Action::Copy => {
                if let Some(e) = ed {
                    send(e.hwnd, 0x0301, 0, 0);
                }
            }
            Action::Paste => {
                if let Some(e) = ed {
                    e.paste_plain()
                }
            }
            Action::SelectAll => {
                if let Some(e) = ed {
                    e.set_selection(0, e.len())
                }
            }
            Action::Find => ui::show_find(wi, FindMode::Find),
            Action::Replace => ui::show_find(wi, FindMode::Replace),
            Action::GoToLine => ui::show_find(wi, FindMode::GoTo),
            Action::FindNext => self.find_next(wi, true),
            Action::FindPrevious => self.find_next(wi, false),
            Action::FindInAllTabs => {
                if !self.windows[wi].find_visible {
                    ui::show_find(wi, FindMode::Find);
                } else {
                    self.find_in_all_tabs(wi);
                }
            }
            Action::ReplaceAll => self.replace_all(wi),
            Action::ToggleMatchCase => self.toggle_find_option(wi, |f| f.match_case = !f.match_case),
            Action::ToggleWholeWord => self.toggle_find_option(wi, |f| f.whole_word = !f.whole_word),
            Action::ToggleWrapAround => self.toggle_find_option(wi, |f| f.wrap_around = !f.wrap_around),
            Action::ToggleRegex => self.toggle_find_option(wi, |f| f.regex = !f.regex),
            Action::Bold => self.apply_edit(wi, |t, s| edit::toggle_wrap(t, s, "**")),
            Action::Italic => self.apply_edit(wi, |t, s| edit::toggle_wrap(t, s, "*")),
            Action::BulletedList => self.apply_edit(wi, |t, s| edit::toggle_list(t, s, false)),
            Action::NumberedList => self.apply_edit(wi, |t, s| edit::toggle_list(t, s, true)),
            Action::InsertLink => self.apply_edit(wi, |t, s| edit::insert_link(t, s, "https://")),
            Action::ClearFormatting => self.apply_edit(wi, edit::clear_formatting),
            Action::StylesMenu => ui::styles_popup(wi),
            Action::FoldSection => self.fold(wi, Some(true)),
            Action::UnfoldSection => self.fold(wi, Some(false)),
            Action::FoldAll => self.fold_all(wi, true),
            Action::UnfoldAll => self.fold_all(wi, false),
            Action::ToggleMarkdownView => {
                let md = self.windows[wi].tabs.get(ti).is_some_and(|t| t.is_markdown_file(&self.settings));
                if let Some(t) = self.windows[wi].tabs.get_mut(ti) {
                    if t.large {
                        self.set_status(wi, "Large files are always shown as plain text");
                        return;
                    }
                    t.view = match (t.view, md) {
                        (View::Formatted, true) => View::Syntax,
                        (View::Formatted, false) => View::Plain,
                        _ => View::Formatted,
                    };
                    self.render_now(wi, ti);
                    self.update_status(wi);
                    self.index_dirty = true;
                }
            }
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                if let Some(t) = self.windows[wi].tabs.get_mut(ti) {
                    t.zoom = match a {
                        Action::ZoomIn => (t.zoom + 10).min(500),
                        Action::ZoomOut => t.zoom.saturating_sub(10).max(10),
                        _ => 100,
                    };
                    if let Some(e) = t.editor {
                        e.set_zoom(t.zoom);
                    }
                    self.update_status(wi);
                }
            }
            Action::ToggleWordWrap => {
                if let Some(t) = self.windows[wi].tabs.get_mut(ti) {
                    t.word_wrap = !t.word_wrap;
                    if let Some(e) = t.editor {
                        e.set_word_wrap(t.word_wrap);
                    }
                }
            }
            Action::ToggleStatusBar => {
                self.settings.status_bar.visible = !self.settings.status_bar.visible;
                for w in 0..self.windows.len() {
                    ui::layout(w);
                }
                self.set_status(wi, "Status bar changed for this session; set status_bar.visible in the settings file to keep it");
            }
            Action::ToggleToolbar => {
                self.settings.toolbar.visible = !self.settings.toolbar.visible;
                for w in 0..self.windows.len() {
                    ui::layout(w);
                }
                self.set_status(wi, "Toolbar changed for this session; set toolbar.visible in the settings file to keep it");
            }
            Action::CycleCount => {
                let next = match self.settings.status_bar.count.as_str() {
                    "words" => "characters",
                    "characters" => "none",
                    _ => "words",
                };
                self.settings.status_bar.count = next.into();
                self.update_status(wi);
            }
            Action::CycleEncoding => self.cycle_format(wi, true),
            Action::CycleLineEnding => self.cycle_format(wi, false),
            Action::SettingsPage => crate::settings_page::open(),
            Action::OpenSettings => {
                let p = self.settings_path.clone();
                self.open_path(wi, &p);
            }
            Action::WriteDefaultSettings => {
                let p = self.settings_path.with_file_name("settings (fresh copy).toml");
                match session::atomic_write(&p, nihil_core::settings::default_settings_text().as_bytes()) {
                    Ok(()) => self.open_path(wi, &p),
                    Err(e) => dialogs::warn(hwnd, &format!("Could not write {}:\n{e}", p.display())),
                }
            }
            Action::RegisterWithWindows => match register::register(&self.settings.files.register_extensions) {
                Ok(()) => dialogs::info(hwnd, "nihil is registered with Windows. It now appears in Open with and in Settings > Apps > Default apps, where you can choose it as the default."),
                Err(e) => dialogs::warn(hwnd, &format!("Registration failed: {e}")),
            },
            Action::OpenDefaultApps => register::open_default_apps(),
            Action::ManagerSwitch | Action::ManagerShut | Action::ManagerReopen | Action::ManagerDelete | Action::ManagerOpenFolder | Action::ManagerClose => {}
        }
    }

    fn cycle_format(&mut self, wi: usize, encoding: bool) {
        let ti = self.windows[wi].active;
        let Some(t) = self.windows[wi].tabs.get_mut(ti) else {
            return;
        };
        if encoding {
            let i = Encoding::ALL
                .iter()
                .position(|e| *e == t.encoding)
                .unwrap_or(0);
            t.encoding = Encoding::ALL[(i + 1) % Encoding::ALL.len()];
        } else {
            let i = LineEnding::ALL
                .iter()
                .position(|e| *e == t.line_ending)
                .unwrap_or(0);
            t.line_ending = LineEnding::ALL[(i + 1) % LineEnding::ALL.len()];
        }
        t.notice = None;
        if t.file.is_some() {
            t.pending_write = true;
            t.last_edit = Some(Instant::now());
        }
        if t.original.is_some() {
            t.original_unsaved = true;
        }
        ui::refresh_tabs(wi);
        self.update_status(wi);
    }

    /// Applies a formatting edit to the active tab as one undo step.
    fn apply_edit(&mut self, wi: usize, f: impl FnOnce(&str, (usize, usize)) -> Edit) {
        let Some(ed) = self.active_editor(wi) else {
            return;
        };
        let text = ed.text();
        let pos = Positions::new(&text);
        let (s, e) = ed.selection();
        let e2 = f(&text, (pos.byte(s), pos.byte(e)));
        let new_text = edit::apply(&text, &e2);
        let new_pos = Positions::new(&new_text);
        ed.set_selection(pos.cp(e2.start), pos.cp(e2.end));
        ed.replace_selection(&e2.insert);
        ed.set_selection(new_pos.cp(e2.select.0), new_pos.cp(e2.select.1));
        let ti = self.windows[wi].active;
        self.on_change(wi, ti);
        self.render_now(wi, ti);
    }

    // ---- folding ------------------------------------------------------------------------------------

    /// Folds (`Some(true)`), unfolds (`Some(false)`) or toggles (`None`) the section at the
    /// cursor (README 7.4).
    pub fn fold(&mut self, wi: usize, want: Option<bool>) {
        let ti = self.windows[wi].active;
        let Some(t) = self.windows[wi].tabs.get(ti) else {
            return;
        };
        let Some(ed) = t.editor else { return };
        if t.view != View::Formatted {
            self.set_status(wi, "Folding works in the formatted view");
            return;
        }
        let text = ed.text();
        let pos = Positions::new(&text);
        let caret = pos.byte(ed.selection().0);
        let doc = markdown::parse(&text);
        let Some(h) = doc
            .heading_at_line(caret)
            .or_else(|| doc.section_at(caret))
            .cloned()
        else {
            self.set_status(wi, "The cursor is not in a section under a heading");
            return;
        };
        self.set_fold(wi, ti, h.line, want);
        // Keep the cursor visible: put it on the heading.
        if let Some(ed) = self.windows[wi].tabs[ti].editor {
            let p = pos.cp(h.line_end);
            ed.set_selection(p, p);
        }
    }

    pub fn set_fold(&mut self, wi: usize, ti: usize, line: usize, want: Option<bool>) {
        let t = &mut self.windows[wi].tabs[ti];
        let folded = t.folded.contains(&line);
        let fold = want.unwrap_or(!folded);
        if fold && !folded {
            t.folded.push(line);
        } else if !fold {
            t.folded.retain(|l| *l != line);
        }
        self.index_dirty = true;
        self.render_now(wi, ti);
    }

    fn fold_all(&mut self, wi: usize, fold: bool) {
        let ti = self.windows[wi].active;
        let Some(t) = self.windows[wi].tabs.get_mut(ti) else {
            return;
        };
        if fold {
            let doc = markdown::parse(&t.text);
            t.folded = doc
                .headings
                .iter()
                .filter(|h| {
                    let r = h.fold_range();
                    r.1 > r.0
                })
                .map(|h| h.line)
                .collect();
        } else {
            t.folded.clear();
        }
        self.index_dirty = true;
        self.render_now(wi, ti);
    }

    /// Unfolds every section hiding a byte offset (find and go to line, README 7.4).
    fn reveal(&mut self, wi: usize, ti: usize, byte: usize) {
        let t = &mut self.windows[wi].tabs[ti];
        if t.folded.is_empty() {
            return;
        }
        let doc = markdown::parse(&t.text);
        let before = t.folded.len();
        t.folded.retain(|line| {
            let hidden = doc
                .headings
                .iter()
                .find(|h| h.line == *line)
                .map(|h| h.fold_range());
            !hidden.is_some_and(|(a, b)| byte >= a && byte < b.max(a + 1))
        });
        if t.folded.len() != before {
            self.render_now(wi, ti);
        }
    }

    // ---- find and replace ---------------------------------------------------------------------------

    fn find_options(&self) -> find::Options {
        let f = self.index.find;
        find::Options {
            match_case: f.match_case,
            whole_word: f.whole_word,
            regex: f.regex,
            escapes: self.settings.find.escapes,
        }
    }

    fn toggle_find_option(&mut self, wi: usize, f: impl FnOnce(&mut nihil_core::index::FindState)) {
        f(&mut self.index.find);
        self.index_dirty = true;
        ui::sync_find_checks(wi);
        self.update_match_count(wi);
    }

    pub fn search(&mut self, wi: usize) -> Option<Search> {
        let q = get_text(self.windows[wi].ui.find_edit);
        if q.is_empty() {
            return None;
        }
        match Search::new(&q, self.find_options()) {
            Ok(s) => Some(s),
            Err(e) => {
                ui::set_match_label(wi, &format!("Pattern: {e}"));
                None
            }
        }
    }

    pub fn update_match_count(&mut self, wi: usize) {
        if !self.windows[wi].find_visible || self.windows[wi].find_mode == FindMode::GoTo {
            return;
        }
        let ti = self.windows[wi].active;
        let Some(s) = self.search(wi) else {
            if get_text(self.windows[wi].ui.find_edit).is_empty() {
                ui::set_match_label(wi, "");
            }
            return;
        };
        let n = self.windows[wi]
            .tabs
            .get(ti)
            .and_then(|t| t.editor)
            .map(|e| s.find_all(&e.text()).len())
            .unwrap_or(0);
        ui::set_match_label(
            wi,
            &match n {
                0 => "No matches".to_string(),
                1 => "1 match".to_string(),
                n => format!("{n} matches"),
            },
        );
    }

    pub fn find_next(&mut self, wi: usize, forward: bool) {
        if self.windows[wi].find_mode == FindMode::GoTo && self.windows[wi].find_visible {
            return self.go_to_line(wi);
        }
        let Some(s) = self.search(wi) else {
            ui::show_find(wi, FindMode::Find);
            return;
        };
        let ti = self.windows[wi].active;
        let Some(ed) = self.active_editor(wi) else {
            return;
        };
        let text = ed.text();
        let pos = Positions::new(&text);
        let (a, b) = ed.selection();
        let wrap = self.index.find.wrap_around;
        let found = if forward {
            s.next(&text, pos.byte(b), wrap)
        } else {
            s.previous(&text, pos.byte(a), wrap)
        };
        match found {
            Some((x, y)) => {
                self.reveal(wi, ti, x);
                ed.set_selection(pos.cp(x), pos.cp(y));
                ed.scroll_caret();
                self.update_match_count(wi);
            }
            None => ui::set_match_label(wi, "No more matches"),
        }
    }

    pub fn replace_one(&mut self, wi: usize) {
        let Some(s) = self.search(wi) else { return };
        let Some(ed) = self.active_editor(wi) else {
            return;
        };
        let text = ed.text();
        let pos = Positions::new(&text);
        let (a, b) = ed.selection();
        let (ba, bb) = (pos.byte(a), pos.byte(b));
        let rep = get_text(self.windows[wi].ui.replace_edit);
        if ba != bb && s.find_all(&text).contains(&(ba, bb)) {
            let r = s.replacement_for(&text, (ba, bb), &rep);
            ed.replace_selection(&r);
        }
        self.find_next(wi, true);
    }

    /// Replace all: one undo step, current tab only (README section 8).
    pub fn replace_all(&mut self, wi: usize) {
        let Some(s) = self.search(wi) else { return };
        let Some(ed) = self.active_editor(wi) else {
            return;
        };
        let text = ed.text();
        let rep = get_text(self.windows[wi].ui.replace_edit);
        let (new_text, n) = s.replace_all(&text, &rep);
        if n == 0 {
            ui::set_match_label(wi, "No matches");
            return;
        }
        let caret = ed.selection().0;
        ed.set_selection(0, ed.len());
        ed.replace_selection(&new_text);
        let c = caret.min(ed.len());
        ed.set_selection(c, c);
        let ti = self.windows[wi].active;
        self.on_change(wi, ti);
        self.render_now(wi, ti);
        ui::set_match_label(wi, &format!("Replaced {n}"));
    }

    /// Find across every open tab (README section 8). Tabs not yet loaded are searched from
    /// their files without loading them. `shut` is not searched.
    pub fn find_in_all_tabs(&mut self, wi: usize) {
        let Some(s) = self.search(wi) else { return };
        let mut lines = Vec::new();
        let mut targets = Vec::new();
        for w in &self.windows {
            for t in &w.tabs {
                let text = match t.editor {
                    Some(e) => e.text(),
                    None => t
                        .file
                        .as_ref()
                        .or(t.original.as_ref())
                        .and_then(|p| std::fs::read(p).ok())
                        .map(|b| textfile::decode(&b).text)
                        .unwrap_or_default(),
                };
                for (a, _) in s.find_all(&text) {
                    let ln = find::line_of(&text, a);
                    let snippet: String = find::line_text(&text, a).chars().take(120).collect();
                    lines.push(format!("{}  ·  line {ln}:  {}", t.label(), snippet.trim()));
                    targets.push((t.id, a));
                }
            }
        }
        let n = targets.len();
        self.windows[wi].results = targets;
        ui::show_results(wi, &lines);
        ui::set_match_label(wi, &format!("{n} in all tabs"));
    }

    pub fn go_to_result(&mut self, wi: usize, i: usize) {
        let Some(&(tab, byte)) = self.windows[wi].results.get(i) else {
            return;
        };
        let Some((w2, t2)) = self.find_tab(tab) else {
            return;
        };
        self.activate(w2, t2);
        self.reveal(w2, t2, byte);
        let t = &self.windows[w2].tabs[t2];
        if let Some(ed) = t.editor {
            let pos = Positions::new(&t.text);
            let p = pos.cp(byte.min(t.text.len()));
            ed.set_selection(p, p);
            ed.scroll_caret();
        }
        ui::bring_to_front(self.windows[w2].hwnd);
    }

    pub fn go_to_line(&mut self, wi: usize) {
        let q = get_text(self.windows[wi].ui.find_edit);
        let Ok(n) = q.trim().parse::<usize>() else {
            ui::set_match_label(wi, "Type a line number");
            return;
        };
        let ti = self.windows[wi].active;
        let Some(t) = self.windows[wi].tabs.get(ti) else {
            return;
        };
        let text = t.text.clone();
        let target_line = n.max(1) - 1;
        let byte = text
            .match_indices('\n')
            .nth(target_line.wrapping_sub(1))
            .map(|(i, _)| i + 1)
            .unwrap_or(if target_line == 0 { 0 } else { text.len() });
        self.reveal(wi, ti, byte);
        if let Some(ed) = self.windows[wi].tabs[ti].editor {
            let pos = Positions::new(&text);
            let p = pos.cp(byte);
            ed.set_selection(p, p);
            ed.scroll_caret();
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(ed.hwnd) };
        }
        ui::hide_find(wi);
    }

    /// Ctrl+click on a link opens it (README 7.1).
    pub fn open_link_at(&mut self, wi: usize, ti: usize, cp: usize) -> bool {
        let t = &self.windows[wi].tabs[ti];
        let Some(doc) = &t.doc else { return false };
        let pos = Positions::new(&t.text);
        if let Some(l) = doc.link_at(pos.byte(cp)) {
            let url = l.url.clone();
            if url.contains("://") || url.starts_with("mailto:") {
                shell_open(&url, None);
                return true;
            }
        }
        false
    }

    pub fn toggle_fold_at_line(&mut self, wi: usize, ti: usize, cp: usize) {
        // An edit is not parsed yet: do that first, so the click finds the right heading.
        if self.windows[wi].tabs[ti].render_due.is_some() {
            self.render_now(wi, ti);
        }
        let t = &self.windows[wi].tabs[ti];
        let Some(doc) = &t.doc else { return };
        let pos = Positions::new(&t.text);
        let b = pos.byte(cp);
        if let Some(line) = doc.heading_at_line(b).map(|h| h.line) {
            self.set_fold(wi, ti, line, None);
        }
    }
}

/// Byte ranges hidden by folds.
pub fn fold_ranges(doc: Option<&Doc>, folded: &[usize]) -> Vec<(usize, usize)> {
    let Some(doc) = doc else { return Vec::new() };
    if folded.is_empty() {
        return Vec::new();
    }
    doc.headings
        .iter()
        .filter(|h| folded.contains(&h.line))
        .map(|h| h.fold_range())
        .filter(|(a, b)| b > a)
        .collect()
}

/// The fold arrow of each heading that has something to fold and is not itself hidden.
fn fold_marks(
    doc: Option<&Doc>,
    folded: &[usize],
    hidden: &[(usize, usize)],
    pos: &Positions,
) -> Vec<FoldMark> {
    let Some(doc) = doc else { return Vec::new() };
    doc.headings
        .iter()
        .filter(|h| {
            let (start, end) = h.fold_range();
            end > start
                && !hidden
                    .iter()
                    .any(|(a, b)| h.line_start >= *a && h.line_start < *b)
        })
        .map(|h| FoldMark {
            cp: pos.cp(h.line_start),
            level: h.level,
            folded: folded.contains(&h.line),
        })
        .collect()
}

pub fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    };
    n(a) == n(b)
}

fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// Reads a file, waiting for a cloud file to arrive rather than treating it as missing
/// (README 5.4: Google Drive may keep files online only).
pub fn read_with_retry(p: &Path) -> std::io::Result<Vec<u8>> {
    let mut last = None;
    for attempt in 0..5 {
        match std::fs::read(p) {
            Ok(b) => return Ok(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(e),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(200 * (attempt + 1)));
            }
        }
    }
    Err(last.unwrap())
}

/// Moves a file to the Recycle Bin. Windows asks first only where it can't (a drive with no
/// Recycle Bin, or a file too big for it), since there the file would be gone for good.
fn recycle(hwnd: HWND, path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::*;
    // A list of paths, each ending in a null, and the list ending in another.
    let mut from: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        hwnd,
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 {
        Err(format!("error {r:#x}"))
    } else if op.fAnyOperationsAborted != 0 {
        Err("cancelled".into())
    } else {
        Ok(())
    }
}

/// Words or characters, as the status bar shows them.
fn count_text(text: &str, view: View, mode: &str) -> String {
    // Markdown marks are not counted, in either view (README section 4).
    let readable = if view != View::Plain {
        markdown::readable_text(text, &markdown::parse(text))
    } else {
        text.to_string()
    };
    let (n, unit) = if mode == "characters" {
        (markdown::count_chars(&readable), "character")
    } else {
        (markdown::count_words(&readable), "word")
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}
