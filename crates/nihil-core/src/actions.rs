//! Every action in nihil, with its default shortcuts (README section 4).
//!
//! Every action is listed here, so every action can be given a shortcut in
//! `settings.toml`, including those with none by default.

/// An action's settings name, its label in menus, and its default shortcuts.
#[derive(Clone, Copy, Debug)]
pub struct ActionInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub defaults: &'static [&'static str],
}

macro_rules! actions {
    ($( $variant:ident = $id:literal, $label:literal, [$($sc:literal),*]; )*) => {
        /// An action that can be bound to keys.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Action { $($variant),* }

        impl Action {
            pub const ALL: &'static [Action] = &[$(Action::$variant),*];

            pub fn info(self) -> ActionInfo {
                match self {
                    $(Action::$variant => ActionInfo { id: $id, label: $label, defaults: &[$($sc),*] }),*
                }
            }

            pub fn from_id(id: &str) -> Option<Action> {
                match id {
                    $($id => Some(Action::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

actions! {
    // File
    NewTab = "new_tab", "New tab", ["Ctrl+N"];
    NewWindow = "new_window", "New window", ["Ctrl+Shift+N"];
    Open = "open", "Open…", ["Ctrl+O"];
    Save = "save", "Save", ["Ctrl+S"];
    SaveAs = "save_as", "Save as…", ["Ctrl+Shift+S"];
    SaveAll = "save_all", "Save all", ["Ctrl+Alt+S"];
    CloseTab = "close_tab", "Close tab", ["Ctrl+W", "Ctrl+F4"];
    TrashNote = "trash_note", "Trash note", [];
    ReopenClosedTab = "reopen_closed_tab", "Reopen closed tab", ["Ctrl+Shift+T"];
    CloseWindow = "close_window", "Close window", ["Alt+F4", "Ctrl+Shift+W"];
    Exit = "exit", "Exit (close every window)", [];
    // Tabs
    NextTab = "next_tab", "Next tab", ["Ctrl+Tab", "Ctrl+PageDown"];
    PreviousTab = "previous_tab", "Previous tab", ["Ctrl+Shift+Tab", "Ctrl+PageUp"];
    MoveTabLeft = "move_tab_left", "Move tab left", ["Ctrl+Shift+PageUp"];
    MoveTabRight = "move_tab_right", "Move tab right", ["Ctrl+Shift+PageDown"];
    MoveTabToNewWindow = "move_tab_to_new_window", "Move tab to new window", [];
    ToggleSideBySide = "toggle_side_by_side", "Toggle side-by-side view", ["Ctrl+Alt+V"];
    SessionManager = "session_manager", "Start page", ["Ctrl+Shift+M"];
    OpenSessionFolder = "open_session_folder", "Open session folder in Explorer", [];
    // Edit
    Undo = "undo", "Undo", ["Ctrl+Z"];
    Redo = "redo", "Redo", ["Ctrl+Y", "Ctrl+Shift+Z"];
    Cut = "cut", "Cut", ["Ctrl+X"];
    Copy = "copy", "Copy", ["Ctrl+C"];
    Paste = "paste", "Paste", ["Ctrl+V", "Shift+Insert"];
    SelectAll = "select_all", "Select all", ["Ctrl+A"];
    Find = "find", "Find…", ["Ctrl+F"];
    Replace = "replace", "Replace…", ["Ctrl+H"];
    FindNext = "find_next", "Find next", ["F3"];
    FindPrevious = "find_previous", "Find previous", ["Shift+F3"];
    FindInAllTabs = "find_in_all_tabs", "Find in all tabs…", ["Ctrl+Shift+F"];
    ReplaceAll = "replace_all", "Replace all", ["Ctrl+Alt+Enter"];
    ToggleMatchCase = "toggle_match_case", "Match case", ["Alt+C"];
    ToggleWholeWord = "toggle_whole_word", "Whole word", ["Alt+W"];
    ToggleWrapAround = "toggle_wrap_around", "Wrap around", ["Alt+A"];
    ToggleRegex = "toggle_regex", "Regular expressions", ["Alt+R"];
    GoToLine = "go_to_line", "Go to line…", ["Ctrl+G"];
    // Format
    Bold = "bold", "Bold", ["Ctrl+B"];
    Italic = "italic", "Italic", ["Ctrl+I"];
    BulletedList = "bulleted_list", "Bulleted list", ["Ctrl+Shift+8"];
    NumberedList = "numbered_list", "Numbered list", ["Ctrl+Shift+7"];
    InsertLink = "insert_link", "Link", ["Ctrl+K"];
    ClearFormatting = "clear_formatting", "Clear formatting", ["Ctrl+Space"];
    StylesMenu = "styles_menu", "Styles menu", ["Ctrl+Alt+M"];
    FoldSection = "fold_section", "Fold section", ["Ctrl+Shift+["];
    UnfoldSection = "unfold_section", "Unfold section", ["Ctrl+Shift+]"];
    FoldAll = "fold_all", "Fold all", ["Ctrl+Alt+["];
    UnfoldAll = "unfold_all", "Unfold all", ["Ctrl+Alt+]"];
    // View
    ToggleMarkdownView = "toggle_markdown_view", "Formatted or syntax view", ["Ctrl+Shift+V"];
    ZoomIn = "zoom_in", "Zoom in", ["Ctrl+Plus", "Ctrl+="];
    ZoomOut = "zoom_out", "Zoom out", ["Ctrl+Minus"];
    ZoomReset = "zoom_reset", "Reset zoom", ["Ctrl+0"];
    ToggleWordWrap = "toggle_word_wrap", "Word wrap", ["Alt+Z"];
    ToggleStatusBar = "toggle_status_bar", "Status bar", [];
    ToggleToolbar = "toggle_toolbar", "Formatting toolbar", [];
    CycleCount = "cycle_count", "Words or characters", ["Ctrl+Shift+C"];
    CycleEncoding = "cycle_encoding", "Change encoding", [];
    CycleLineEnding = "cycle_line_ending", "Change line endings", [];
    // Settings and Windows
    SettingsPage = "settings_page", "Settings…", ["Ctrl+,"];
    OpenSettings = "open_settings", "Settings file", [];
    WriteDefaultSettings = "write_default_settings", "Write a fresh settings file", [];
    RegisterWithWindows = "register_with_windows", "Register with Windows", [];
    OpenDefaultApps = "open_default_apps", "Open Default apps", [];
    // Start page (these work while the start page is showing)
    ManagerSwitch = "manager_switch_to_tab", "Open the selected note", ["Enter"];
    ManagerShut = "manager_shut", "Shut", ["Delete"];
    ManagerReopen = "manager_reopen", "Reopen", ["Ctrl+O"];
    ManagerDelete = "manager_delete", "Delete for good", ["Shift+Delete"];
    ManagerOpenFolder = "manager_open_folder", "Open folder in Explorer", ["Ctrl+E"];
    ManagerClose = "manager_close", "Back to the last tab", ["Escape"];
}

impl Action {
    pub fn id(self) -> &'static str {
        self.info().id
    }

    pub fn label(self) -> &'static str {
        self.info().label
    }

    /// Actions that work on the active tab, so do nothing while the start page shows.
    pub fn needs_tab(self) -> bool {
        use Action::*;
        matches!(
            self,
            Save | SaveAs
                | CloseTab
                | TrashNote
                | MoveTabLeft
                | MoveTabRight
                | MoveTabToNewWindow
                | ToggleSideBySide
                | Undo
                | Redo
                | Cut
                | Copy
                | Paste
                | SelectAll
                | Find
                | Replace
                | FindNext
                | FindPrevious
                | ReplaceAll
                | GoToLine
                | Bold
                | Italic
                | BulletedList
                | NumberedList
                | InsertLink
                | ClearFormatting
                | StylesMenu
                | FoldSection
                | UnfoldSection
                | FoldAll
                | UnfoldAll
                | ToggleMarkdownView
                | ZoomIn
                | ZoomOut
                | ZoomReset
                | ToggleWordWrap
                | CycleEncoding
                | CycleLineEnding
        )
    }

    /// Actions that only apply on the start page. Their shortcuts may
    /// repeat a main-window shortcut without clashing.
    pub fn is_manager_action(self) -> bool {
        self.id().starts_with("manager_")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_round_trip() {
        let mut seen = std::collections::HashSet::new();
        for a in Action::ALL {
            assert!(seen.insert(a.id()), "duplicate id {}", a.id());
            assert_eq!(Action::from_id(a.id()), Some(*a));
        }
    }
}
