//! `settings.toml` (README section 9).

use crate::actions::Action;
use crate::shortcut::Chord;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

const TEMPLATE: &str = include_str!("default_settings.toml");

/// The complete default settings file, with every setting and every action listed.
pub fn default_settings_text() -> String {
    let mut lines = String::new();
    for a in Action::ALL {
        let info = a.info();
        let list: Vec<String> = info.defaults.iter().map(|s| format!("{:?}", s)).collect();
        lines.push_str(&format!(
            "# {}\n{} = [{}]\n",
            info.label,
            info.id,
            list.join(", ")
        ));
    }
    // A Windows checkout with autocrlf gives the template CRLF line endings, so
    // normalise before filling in the shortcuts.
    TEMPLATE
        .replace("\r\n", "\n")
        .replace("{shortcuts}\n", &lines)
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub session: Session,
    pub files: Files,
    pub editor: Editor,
    pub interface: Interface,
    pub theme: Theme,
    pub markdown: Markdown,
    pub status_bar: StatusBar,
    pub toolbar: Toolbar,
    pub menus: Vec<MenuDef>,
    pub find: Find,
    pub styles: Vec<StyleDef>,
    pub shortcuts: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Session {
    pub folder: String,
    pub note_name_length: usize,
    pub autosave_pause_ms: u64,
    pub autosave_max_interval_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Files {
    pub large_file_warning_mb: f64,
    pub open_in: String,
    pub new_note_encoding: String,
    pub new_note_line_ending: String,
    pub register_extensions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    pub font: String,
    pub font_size: f32,
    pub line_height: f32,
    pub code_font: String,
    pub code_font_size: f32,
    pub word_wrap: bool,
    pub tab_width: u32,
    pub tab_inserts_spaces: bool,
}

/// The tabs, menus, toolbar and status bar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Interface {
    pub font: String,
    /// In points.
    pub font_size: f32,
}

impl Default for Interface {
    fn default() -> Self {
        Interface {
            font: DEFAULT_FONT.into(),
            font_size: 11.0,
        }
    }
}

/// nihil's own font, built into the program from A. V. Hershey's Roman Duplex.
pub const DEFAULT_FONT: &str = "Hershey Roman Duplex";

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub mode: String,
    pub light: Colors,
    pub dark: Colors,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub background: String,
    pub text: String,
    pub heading: String,
    pub link: String,
    pub quote: String,
    pub code: String,
    pub code_background: String,
    pub list_marker: String,
    pub rule: String,
    pub table: String,
    pub mark: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Markdown {
    pub enabled: bool,
    pub extensions: Vec<String>,
    pub reveal_marks_on_current_line: bool,
    pub headings: Headings,
    pub style: MarkdownStyle,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Headings {
    pub h1: f32,
    pub h2: f32,
    pub h3: f32,
    pub h4: f32,
    pub h5: f32,
    pub h6: f32,
    pub bold: bool,
    pub space_before: f32,
}

impl Headings {
    pub fn scale(&self, level: u8) -> f32 {
        match level {
            1 => self.h1,
            2 => self.h2,
            3 => self.h3,
            4 => self.h4,
            5 => self.h5,
            _ => self.h6,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MarkdownStyle {
    pub underline_links: bool,
    pub italic_quotes: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StatusBar {
    pub visible: bool,
    pub count: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Toolbar {
    pub visible: bool,
    pub buttons: Vec<String>,
}

/// A dropdown menu at the left of the command bar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuDef {
    pub name: String,
    pub items: Vec<String>,
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

pub fn default_menus() -> Vec<MenuDef> {
    vec![
        MenuDef {
            name: "File".into(),
            items: strings(&[
                "new_tab", "open", "save", "save_as", "-", "session_manager", "-", "close_tab", "trash_note",
            ]),
        },
        MenuDef {
            name: "Edit".into(),
            items: strings(&["undo", "redo", "-", "find", "replace", "go_to_line"]),
        },
    ]
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Find {
    pub escapes: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleDef {
    pub name: String,
    pub markdown: String,
    #[serde(default)]
    pub shortcut: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let shortcuts = Action::ALL
            .iter()
            .map(|a| {
                (
                    a.id().to_string(),
                    a.info().defaults.iter().map(|s| s.to_string()).collect(),
                )
            })
            .collect();
        Settings {
            session: Session::default(),
            files: Files::default(),
            editor: Editor::default(),
            interface: Interface::default(),
            theme: Theme::default(),
            markdown: Markdown::default(),
            status_bar: StatusBar::default(),
            toolbar: Toolbar::default(),
            menus: default_menus(),
            find: Find::default(),
            styles: default_styles(),
            shortcuts,
        }
    }
}

fn default_styles() -> Vec<StyleDef> {
    [
        ("H1", "#", "Ctrl+Alt+1"),
        ("H2", "##", "Ctrl+Alt+2"),
        ("H3", "###", "Ctrl+Alt+3"),
        ("H4", "####", "Ctrl+Alt+4"),
        ("Quote", ">", "Ctrl+Alt+Q"),
        ("Body", "", "Ctrl+Alt+0"),
    ]
    .into_iter()
    .map(|(n, m, s)| StyleDef {
        name: n.into(),
        markdown: m.into(),
        shortcut: vec![s.into()],
    })
    .collect()
}

impl Default for Session {
    fn default() -> Self {
        Session {
            folder: String::new(),
            note_name_length: 40,
            autosave_pause_ms: 1000,
            autosave_max_interval_ms: 5000,
        }
    }
}

impl Default for Files {
    fn default() -> Self {
        Files {
            large_file_warning_mb: 10.0,
            open_in: "tab".into(),
            new_note_encoding: "utf-8".into(),
            new_note_line_ending: "crlf".into(),
            register_extensions: vec!["txt".into(), "md".into(), "markdown".into()],
        }
    }
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            font: DEFAULT_FONT.into(),
            font_size: 12.0,
            line_height: 1.2,
            code_font: "Cascadia Mono".into(),
            code_font_size: 10.0,
            word_wrap: true,
            tab_width: 4,
            tab_inserts_spaces: false,
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            mode: "system".into(),
            light: Colors::light(),
            dark: Colors::dark(),
        }
    }
}

impl Colors {
    fn light() -> Self {
        Colors {
            background: "#FFFFFF".into(),
            text: "#1F1F1F".into(),
            heading: "#1F1F1F".into(),
            link: "#0B57D0".into(),
            quote: "#5F6368".into(),
            code: "#1F1F1F".into(),
            code_background: "#F1F3F4".into(),
            list_marker: "#5F6368".into(),
            rule: "#9AA0A6".into(),
            table: "#3C4043".into(),
            mark: "#9AA0A6".into(),
        }
    }

    fn dark() -> Self {
        Colors {
            background: "#1E1E1E".into(),
            text: "#E3E3E3".into(),
            heading: "#F1F1F1".into(),
            link: "#8AB4F8".into(),
            quote: "#A8ACB1".into(),
            code: "#E3E3E3".into(),
            code_background: "#2D2E30".into(),
            list_marker: "#A8ACB1".into(),
            rule: "#6F7378".into(),
            table: "#C9CCCF".into(),
            mark: "#6F7378".into(),
        }
    }

    fn all(&self) -> [(&'static str, &str); 11] {
        [
            ("background", &self.background),
            ("text", &self.text),
            ("heading", &self.heading),
            ("link", &self.link),
            ("quote", &self.quote),
            ("code", &self.code),
            ("code_background", &self.code_background),
            ("list_marker", &self.list_marker),
            ("rule", &self.rule),
            ("table", &self.table),
            ("mark", &self.mark),
        ]
    }
}

impl Default for Markdown {
    fn default() -> Self {
        Markdown {
            enabled: true,
            extensions: vec!["md".into(), "markdown".into()],
            reveal_marks_on_current_line: true,
            headings: Headings::default(),
            style: MarkdownStyle::default(),
        }
    }
}

impl Default for Headings {
    fn default() -> Self {
        Headings {
            h1: 1.3,
            h2: 1.2,
            h3: 1.1,
            h4: 1.05,
            h5: 1.0,
            h6: 1.0,
            bold: true,
            space_before: 6.0,
        }
    }
}

impl Default for MarkdownStyle {
    fn default() -> Self {
        MarkdownStyle {
            underline_links: true,
            italic_quotes: false,
        }
    }
}

impl Default for StatusBar {
    fn default() -> Self {
        StatusBar {
            visible: true,
            count: "words".into(),
        }
    }
}

impl Default for Toolbar {
    fn default() -> Self {
        Toolbar {
            visible: true,
            buttons: strings(&[
                "styles_menu",
                "|",
                "bold",
                "italic",
                "|",
                "bulleted_list",
                "numbered_list",
                "|",
                "insert_link",
                "clear_formatting",
            ]),
        }
    }
}

impl Default for Find {
    fn default() -> Self {
        Find { escapes: true }
    }
}

/// A mistake in the settings file, with the line it is on when that can be found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(l) => write!(f, "line {l}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// Parses an `#RRGGBB` colour.
pub fn parse_color(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn line_of(text: &str, needle: &str) -> Option<usize> {
    text.lines().position(|l| l.contains(needle)).map(|i| i + 1)
}

impl Settings {
    /// Parses a settings file. Missing settings take their defaults. On any mistake the
    /// whole file is rejected, so the caller can keep the last working settings.
    pub fn parse(text: &str) -> Result<Settings, Vec<Problem>> {
        let s: Settings = toml::from_str(text).map_err(|e| {
            let line = e
                .span()
                .map(|sp| text[..sp.start.min(text.len())].matches('\n').count() + 1);
            let mut message = e.message().trim().to_string();
            for (t, word) in [
                ("f32", "a number"),
                ("f64", "a number"),
                ("u64", "a whole number"),
                ("u32", "a whole number"),
                ("usize", "a whole number"),
                ("a boolean", "true or false"),
            ] {
                message = message.replace(t, word);
            }
            vec![Problem { line, message }]
        })?;
        let mut problems = Vec::new();
        let mut bad = |needle: &str, message: String| {
            problems.push(Problem {
                line: line_of(text, needle),
                message,
            })
        };

        for (name, colors) in [("light", &s.theme.light), ("dark", &s.theme.dark)] {
            for (key, value) in colors.all() {
                if parse_color(value).is_none() {
                    bad(
                        value,
                        format!(
                            "[theme.{name}] {key} = \"{value}\" is not a colour like \"#1F1F1F\""
                        ),
                    );
                }
            }
        }
        if !["system", "light", "dark"].contains(&s.theme.mode.as_str()) {
            bad(
                "mode",
                format!(
                    "theme mode \"{}\" must be \"system\", \"light\" or \"dark\"",
                    s.theme.mode
                ),
            );
        }
        for m in &s.menus {
            if let Err(ids) = crate::menus::parse_items(&m.items) {
                for id in ids {
                    bad(
                        &format!("\"{id}\""),
                        format!("menu \"{}\": \"{id}\" is not an action", m.name),
                    );
                }
            }
        }
        if let Err(ids) = crate::menus::parse_toolbar(&s.toolbar.buttons) {
            for id in ids {
                bad(
                    &format!("\"{id}\""),
                    format!("toolbar: \"{id}\" is not an action"),
                );
            }
        }
        if !["tab", "window"].contains(&s.files.open_in.as_str()) {
            bad(
                "open_in",
                format!(
                    "open_in \"{}\" must be \"tab\" or \"window\"",
                    s.files.open_in
                ),
            );
        }
        if crate::textfile::Encoding::from_setting(&s.files.new_note_encoding).is_none() {
            bad(
                "new_note_encoding",
                format!(
                    "\"{}\" is not an encoding nihil writes",
                    s.files.new_note_encoding
                ),
            );
        }
        if crate::textfile::LineEnding::from_setting(&s.files.new_note_line_ending).is_none() {
            bad(
                "new_note_line_ending",
                format!(
                    "\"{}\" must be \"crlf\" or \"lf\"",
                    s.files.new_note_line_ending
                ),
            );
        }
        if !["words", "characters", "none"].contains(&s.status_bar.count.as_str()) {
            bad(
                "count",
                format!(
                    "count \"{}\" must be \"words\", \"characters\" or \"none\"",
                    s.status_bar.count
                ),
            );
        }
        if s.editor.font_size <= 0.0 || s.editor.code_font_size <= 0.0 {
            bad("font_size", "font sizes must be more than 0".into());
        }
        if s.session.autosave_pause_ms == 0 || s.session.autosave_max_interval_ms == 0 {
            bad("autosave", "autosave times must be more than 0".into());
        }
        for st in &s.styles {
            if st.name.trim().is_empty() {
                bad("[[styles]]", "a style has no name".into());
            }
        }
        for (id, keys) in &s.shortcuts {
            if Action::from_id(id).is_none() {
                bad(
                    &format!("{id} ="),
                    format!("\"{id}\" is not an action nihil has"),
                );
            }
            for k in keys {
                if let Err(e) = Chord::parse(k) {
                    bad(&format!("\"{k}\""), format!("shortcut for {id}: {e}"));
                }
            }
        }
        for st in &s.styles {
            for k in &st.shortcut {
                if let Err(e) = Chord::parse(k) {
                    bad(
                        &format!("\"{k}\""),
                        format!("shortcut for style {}: {e}", st.name),
                    );
                }
            }
        }
        if problems.is_empty() {
            Ok(s)
        } else {
            Err(problems)
        }
    }

    pub fn shortcuts_for(&self, action: Action) -> Vec<String> {
        match self.shortcuts.get(action.id()) {
            Some(v) => v.clone(),
            None => action
                .info()
                .defaults
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }

    pub fn is_markdown_extension(&self, ext: &str) -> bool {
        self.markdown.enabled
            && self
                .markdown
                .extensions
                .iter()
                .any(|e| e.eq_ignore_ascii_case(ext.trim_start_matches('.')))
    }

    pub fn large_file_bytes(&self) -> u64 {
        (self.files.large_file_warning_mb * 1024.0 * 1024.0) as u64
    }
}

/// Returns the settings text with `[session] folder` set, changing nothing else in the
/// file (its comments and the person's own edits stay as they are).
pub fn with_session_folder(text: &str, folder: &str) -> String {
    let value = if folder.contains('\'') || folder.contains('\n') {
        format!("\"{}\"", folder.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("'{folder}'")
    };
    let mut out = Vec::new();
    let mut section = String::new();
    let mut done = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if section == "[session]" && !done {
                out.push(format!("folder = {value}\n"));
                done = true;
            }
            section = trimmed.to_string();
        }
        let is_folder = section == "[session]"
            && !done
            && trimmed
                .split('=')
                .next()
                .is_some_and(|k| k.trim() == "folder");
        if is_folder {
            let nl = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            out.push(format!("folder = {value}{nl}"));
            done = true;
        } else {
            out.push(line.to_string());
        }
    }
    let mut result: String = out.concat();
    if !done {
        if section == "[session]" {
            if !result.ends_with('\n') {
                result.push('\n');
            }
            result.push_str(&format!("folder = {value}\n"));
        } else {
            result = format!("[session]\nfolder = {value}\n\n{result}");
        }
    }
    result
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Binding {
    Action(Action),
    /// The style at this position in `[[styles]]`.
    Style(usize),
}

/// Shortcuts resolved from settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keymap {
    pub main: HashMap<Chord, Binding>,
    pub manager: HashMap<Chord, Action>,
    pub by_binding: BTreeMap<Binding, Vec<Chord>>,
}

impl Keymap {
    /// The first shortcut of a binding, for showing in menus.
    pub fn label(&self, b: Binding) -> Option<String> {
        self.by_binding
            .get(&b)
            .and_then(|v| v.first())
            .map(|c| c.to_string())
    }
}

/// A shortcut given to more than one action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub chord: Chord,
    pub names: Vec<String>,
}

impl Settings {
    fn binding_name(&self, b: Binding) -> String {
        match b {
            Binding::Action(a) => a.id().to_string(),
            Binding::Style(i) => format!(
                "style {}",
                self.styles.get(i).map(|s| s.name.as_str()).unwrap_or("?")
            ),
        }
    }

    /// Builds the keymap. Bindings caught in a clash keep the shortcuts they had in
    /// `previous` (the last working keymap), as README section 4 asks; with no previous
    /// keymap they get none until the clash is fixed.
    pub fn keymap(&self, previous: Option<&Keymap>) -> (Keymap, Vec<Clash>) {
        let mut wanted: Vec<(Binding, Chord)> = Vec::new();
        for a in Action::ALL {
            for k in self.shortcuts_for(*a) {
                if let Ok(c) = Chord::parse(&k) {
                    wanted.push((Binding::Action(*a), c));
                }
            }
        }
        for (i, st) in self.styles.iter().enumerate() {
            for k in &st.shortcut {
                if let Ok(c) = Chord::parse(k) {
                    wanted.push((Binding::Style(i), c));
                }
            }
        }
        let is_mgr = |b: &Binding| matches!(b, Binding::Action(a) if a.is_manager_action());

        // Find clashes separately for the main window and the start page.
        let mut owners: HashMap<(bool, Chord), Vec<Binding>> = HashMap::new();
        for (b, c) in &wanted {
            let v = owners.entry((is_mgr(b), *c)).or_default();
            if !v.contains(b) {
                v.push(*b);
            }
        }
        let mut clashes = Vec::new();
        let mut clashing: std::collections::BTreeSet<Binding> = Default::default();
        for ((_, chord), bs) in &owners {
            if bs.len() > 1 {
                clashing.extend(bs.iter().copied());
                let mut names: Vec<String> = bs.iter().map(|b| self.binding_name(*b)).collect();
                names.sort();
                clashes.push(Clash {
                    chord: *chord,
                    names,
                });
            }
        }
        clashes.sort_by(|a, b| a.names.cmp(&b.names));

        let mut km = Keymap::default();
        let add = |km: &mut Keymap, b: Binding, c: Chord| {
            if is_mgr(&b) {
                if let Binding::Action(a) = b {
                    km.manager.entry(c).or_insert(a);
                }
            } else {
                km.main.entry(c).or_insert(b);
            }
            let v = km.by_binding.entry(b).or_default();
            if !v.contains(&c) {
                v.push(c);
            }
        };
        for (b, c) in &wanted {
            if !clashing.contains(b) {
                add(&mut km, *b, *c);
            }
        }
        if let Some(prev) = previous {
            for b in &clashing {
                if let Some(chords) = prev.by_binding.get(b) {
                    for c in chords {
                        let taken = if is_mgr(b) {
                            km.manager.contains_key(c)
                        } else {
                            km.main.contains_key(c)
                        };
                        if !taken {
                            add(&mut km, *b, *c);
                        }
                    }
                }
            }
        }
        (km, clashes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_matches_defaults() {
        let text = default_settings_text();
        let parsed = Settings::parse(&text).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(parsed, Settings::default());
        // Every action is listed in the file.
        for a in Action::ALL {
            assert!(
                text.contains(&format!("\n{} = [", a.id())),
                "{} missing",
                a.id()
            );
        }
    }

    #[test]
    fn unknown_menu_and_toolbar_ids_name_their_line() {
        let e = Settings::parse("[toolbar]\nbuttons = [\"bold\", \"bolt\"]\n").unwrap_err();
        assert_eq!(e[0].line, Some(2));
        let e = Settings::parse("[[menus]]\nname = \"X\"\nitems = [\"sav\"]\n").unwrap_err();
        assert_eq!(e[0].line, Some(3));
        let s = Settings::parse("menus = []\n").unwrap();
        assert!(s.menus.is_empty());
    }

    #[test]
    fn default_text_ignores_template_line_endings() {
        assert!(!default_settings_text().contains("{shortcuts}"));
        assert!(!default_settings_text().contains('\r'));
    }

    #[test]
    fn sets_session_folder() {
        let t = default_settings_text();
        let out = with_session_folder(&t, r"C:\Users\me\nihil");
        assert_eq!(
            Settings::parse(&out).unwrap().session.folder,
            r"C:\Users\me\nihil"
        );
        assert_eq!(out.len(), t.len() + r"C:\Users\me\nihil".len());
        let out = with_session_folder("", r"G:\My Drive\it's");
        assert_eq!(
            Settings::parse(&out).unwrap().session.folder,
            r"G:\My Drive\it's"
        );
        let out = with_session_folder("[editor]\nfont_size = 12\n", "D:\\x");
        let s = Settings::parse(&out).unwrap();
        assert_eq!(
            (s.session.folder.as_str(), s.editor.font_size),
            ("D:\\x", 12.0)
        );
    }

    #[test]
    fn default_keymap_has_no_clashes() {
        let (km, clashes) = Settings::default().keymap(None);
        assert!(clashes.is_empty(), "{clashes:?}");
        assert_eq!(
            km.main.get(&Chord::parse("Ctrl+N").unwrap()),
            Some(&Binding::Action(Action::NewTab))
        );
        assert_eq!(
            km.main.get(&Chord::parse("Ctrl+Alt+1").unwrap()),
            Some(&Binding::Style(0))
        );
        assert_eq!(
            km.manager.get(&Chord::parse("Ctrl+O").unwrap()),
            Some(&Action::ManagerReopen)
        );
    }

    #[test]
    fn errors_name_the_line() {
        let e = Settings::parse("[editor]\nfont_size = \"big\"\n").unwrap_err();
        assert_eq!(e[0].line, Some(2));
        let e = Settings::parse("[editor]\nfontsize = 3\n").unwrap_err();
        assert_eq!(e[0].line, Some(2));
        let e = Settings::parse("[shortcuts]\nfind = [\"Ctrl+Nope\"]\n").unwrap_err();
        assert_eq!(e[0].line, Some(2));
        let e = Settings::parse("[theme.light]\nbackground = \"white\"\ntext=\"#000000\"\nheading=\"#000000\"\nlink=\"#000000\"\nquote=\"#000000\"\ncode=\"#000000\"\ncode_background=\"#000000\"\nlist_marker=\"#000000\"\nrule=\"#000000\"\ntable=\"#000000\"\nmark=\"#000000\"\n").unwrap_err();
        assert_eq!(e[0].line, Some(2));
    }

    #[test]
    fn partial_file_uses_defaults() {
        let s = Settings::parse("[editor]\nfont_size = 14\n").unwrap();
        assert_eq!(s.editor.font_size, 14.0);
        assert_eq!(s.editor.font, DEFAULT_FONT);
        assert_eq!(s.shortcuts_for(Action::Find), vec!["Ctrl+F"]);
    }

    #[test]
    fn clashes_keep_last_working_shortcuts() {
        let (prev, _) = Settings::default().keymap(None);
        let s = Settings::parse("[shortcuts]\nfind = [\"Ctrl+B\"]\n").unwrap();
        let (km, clashes) = s.keymap(Some(&prev));
        assert_eq!(clashes.len(), 1);
        assert_eq!(clashes[0].names, vec!["bold", "find"]);
        assert_eq!(
            km.main.get(&Chord::parse("Ctrl+F").unwrap()),
            Some(&Binding::Action(Action::Find))
        );
        assert_eq!(
            km.main.get(&Chord::parse("Ctrl+B").unwrap()),
            Some(&Binding::Action(Action::Bold))
        );
        // Shortcuts can be removed.
        let s = Settings::parse("[shortcuts]\nfind = []\n").unwrap();
        let (km, _) = s.keymap(None);
        assert!(!km.main.contains_key(&Chord::parse("Ctrl+F").unwrap()));
    }
}
