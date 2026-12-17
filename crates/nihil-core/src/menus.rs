//! What goes in the dropdown menus, the settings menu and the toolbar.
//!
//! The dropdowns at the left of the command bar and the buttons in the toolbar come from
//! `settings.toml`. Every action that is not in a dropdown goes in the settings menu (the
//! gear at the right), grouped as below, so nothing is ever out of reach.

use crate::actions::Action;

/// One line of a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Action(Action),
    /// The styles from `[[styles]]`, as a submenu.
    Styles,
    Separator,
}

/// One toolbar slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Action(Action),
    /// A small gap between groups of buttons.
    Gap,
}

/// The id that stands for the styles submenu in a menu's items.
pub const STYLES: &str = "styles";
/// The id that stands for a separator line in a menu, or a gap in the toolbar.
pub const SEPARATOR: &str = "-";

/// Reads a menu's items. Returns the ids that are not actions.
pub fn parse_items(ids: &[String]) -> Result<Vec<Entry>, Vec<String>> {
    let mut out = Vec::new();
    let mut bad = Vec::new();
    for id in ids {
        match id.as_str() {
            SEPARATOR => out.push(Entry::Separator),
            STYLES => out.push(Entry::Styles),
            s => match Action::from_id(s) {
                Some(a) if !is_manager(a) => out.push(Entry::Action(a)),
                _ => bad.push(id.clone()),
            },
        }
    }
    if bad.is_empty() {
        Ok(out)
    } else {
        Err(bad)
    }
}

/// Reads the toolbar's buttons. Returns the ids that are not actions.
pub fn parse_toolbar(ids: &[String]) -> Result<Vec<Slot>, Vec<String>> {
    let mut out = Vec::new();
    let mut bad = Vec::new();
    for id in ids {
        match id.as_str() {
            SEPARATOR | "|" => out.push(Slot::Gap),
            s => match Action::from_id(s) {
                Some(a) if !is_manager(a) => out.push(Slot::Action(a)),
                _ => bad.push(id.clone()),
            },
        }
    }
    if bad.is_empty() {
        Ok(out)
    } else {
        Err(bad)
    }
}

/// Start page actions only work on the start page, so they are never in menus.
pub fn is_manager(a: Action) -> bool {
    a.id().starts_with("manager_")
}

/// Every action, grouped as the settings menu shows it. The "Settings" group is shown
/// at the top of the settings menu itself; the others become its submenus.
pub fn groups() -> Vec<(&'static str, Vec<Entry>)> {
    use Action::*;
    use Entry::{Action as A, Separator as S};
    vec![
        (
            "Settings",
            vec![
                A(SettingsPage),
                A(OpenSettings),
                A(WriteDefaultSettings),
                S,
                A(RegisterWithWindows),
                A(OpenDefaultApps),
            ],
        ),
        (
            "File",
            vec![
                A(NewTab),
                A(NewWindow),
                A(Open),
                A(Save),
                A(SaveAs),
                A(SaveAll),
                S,
                A(SessionManager),
                A(ReopenClosedTab),
                A(OpenSessionFolder),
                S,
                A(CloseTab),
                A(TrashNote),
                A(CloseWindow),
                A(Exit),
            ],
        ),
        (
            "Edit",
            vec![
                A(Undo),
                A(Redo),
                S,
                A(Cut),
                A(Copy),
                A(Paste),
                A(SelectAll),
                S,
                A(Find),
                A(FindNext),
                A(FindPrevious),
                A(Replace),
                A(ReplaceAll),
                A(FindInAllTabs),
                A(GoToLine),
                S,
                A(ToggleMatchCase),
                A(ToggleWholeWord),
                A(ToggleWrapAround),
                A(ToggleRegex),
            ],
        ),
        (
            "Format",
            vec![
                Entry::Styles,
                A(Bold),
                A(Italic),
                A(BulletedList),
                A(NumberedList),
                A(InsertLink),
                A(ClearFormatting),
                A(StylesMenu),
                S,
                A(FoldSection),
                A(UnfoldSection),
                A(FoldAll),
                A(UnfoldAll),
            ],
        ),
        (
            "View",
            vec![
                A(ToggleMarkdownView),
                A(ToggleWordWrap),
                A(ToggleToolbar),
                A(ToggleStatusBar),
                A(CycleCount),
                S,
                A(ZoomIn),
                A(ZoomOut),
                A(ZoomReset),
                S,
                A(NextTab),
                A(PreviousTab),
                A(MoveTabLeft),
                A(MoveTabRight),
                A(MoveTabToNewWindow),
                A(ToggleSideBySide),
                S,
                A(CycleEncoding),
                A(CycleLineEnding),
            ],
        ),
    ]
}

/// The settings menu: every group with the entries already in a dropdown taken out.
/// Separators are tidied so none is doubled or left at either end; empty groups are dropped.
pub fn settings_menu(dropdowns: &[Vec<Entry>]) -> Vec<(&'static str, Vec<Entry>)> {
    let placed = |e: &Entry| {
        !matches!(e, Entry::Separator) && dropdowns.iter().any(|d| d.contains(e))
    };
    groups()
        .into_iter()
        .map(|(name, items)| {
            let kept: Vec<Entry> = items.into_iter().filter(|e| !placed(e)).collect();
            (name, tidy(kept))
        })
        .filter(|(_, items)| !items.is_empty())
        .collect()
}

/// Removes separators at either end and doubled ones.
pub fn tidy(items: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for e in items {
        if e == Entry::Separator && matches!(out.last(), None | Some(Entry::Separator)) {
            continue;
        }
        out.push(e);
    }
    while out.last() == Some(&Entry::Separator) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_reachable() {
        let all: Vec<Entry> = groups().into_iter().flat_map(|(_, i)| i).collect();
        for a in Action::ALL {
            if !is_manager(*a) {
                assert!(all.contains(&Entry::Action(*a)), "{} missing", a.id());
            }
        }
    }

    #[test]
    fn placed_entries_leave_the_settings_menu() {
        let file = parse_items(&["save".into(), "-".into(), "open".into()]).unwrap();
        let menu = settings_menu(&[file]);
        let flat: Vec<Entry> = menu.iter().flat_map(|(_, i)| i.clone()).collect();
        assert!(!flat.contains(&Entry::Action(Action::Save)));
        assert!(flat.contains(&Entry::Action(Action::SaveAs)));
        for (_, items) in &menu {
            assert_ne!(items.first(), Some(&Entry::Separator));
            assert_ne!(items.last(), Some(&Entry::Separator));
            assert!(!items.windows(2).any(|w| w[0] == Entry::Separator && w[1] == Entry::Separator));
        }
    }

    #[test]
    fn unknown_ids_are_reported() {
        let e = parse_items(&["save".into(), "sav".into(), "manager_shut".into()]).unwrap_err();
        assert_eq!(e, vec!["sav".to_string(), "manager_shut".to_string()]);
        assert!(parse_toolbar(&["bold".into(), "|".into()]).is_ok());
    }
}
