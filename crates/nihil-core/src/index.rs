//! The session index (README 5.1): tab order, the active tab, cursor and scroll positions,
//! folded headings and window placement. It is a convenience: if it is lost or damaged the
//! session is rebuilt from the files in `open`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::time::SystemTime;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Index {
    pub windows: Vec<WindowState>,
    pub tabs: Vec<TabState>,
    /// Shut notes, most recently shut last, for "Reopen closed tab".
    pub recently_shut: Vec<String>,
    /// Shut working copies whose original was never saved: (file in shut, original path).
    pub unsaved_originals: Vec<UnsavedOriginal>,
    pub find: FindState,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub active_tab: usize,
    /// Stable tab identities for the two notes shown side by side.
    pub split_first: String,
    pub split_second: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabState {
    pub window: u32,
    /// The tab's file name in `open`. Empty for a large file opened without a working copy.
    pub file: String,
    /// For a file from elsewhere: the original's full path.
    pub original: String,
    /// The working copy holds changes not yet saved to the original.
    pub original_unsaved: bool,
    pub caret: usize,
    pub scroll_line: usize,
    /// Line numbers (from 0) of folded headings.
    pub folded: Vec<usize>,
    /// "formatted", "syntax" or "plain"; empty means the default for the file type.
    pub view: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnsavedOriginal {
    pub file: String,
    pub original: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FindState {
    pub match_case: bool,
    pub whole_word: bool,
    pub wrap_around: bool,
    pub regex: bool,
}

impl Default for FindState {
    fn default() -> Self {
        FindState {
            match_case: false,
            whole_word: false,
            wrap_around: true,
            regex: false,
        }
    }
}

impl Index {
    /// Reads the index. A missing or damaged index gives `None`, and the caller rebuilds.
    pub fn parse(text: &str) -> Option<Index> {
        toml::from_str(text).ok()
    }

    pub fn to_text(&self) -> String {
        let body = toml::to_string(self).unwrap_or_default();
        format!("# nihil session index. Safe to delete: nihil rebuilds it from the files in \"open\".\n{body}")
    }

    /// Brings the index in line with what is in `open` at start (README 5.6, "Changes made in
    /// Explorer"): tabs whose files are gone from `open` are dropped; files in `open` that
    /// the index does not know become tabs at the end of the first window, oldest edit
    /// first. `files` are the names and modified times of the files in `open`.
    pub fn reconcile(mut self, files: &[(String, Option<SystemTime>)]) -> Index {
        let present: HashSet<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        self.tabs.retain(|t| {
            if t.file.is_empty() {
                !t.original.is_empty() && Path::new(&t.original).exists()
            } else {
                present.contains(t.file.as_str())
            }
        });
        let known: HashSet<String> = self.tabs.iter().map(|t| t.file.clone()).collect();
        let mut new: Vec<&(String, Option<SystemTime>)> =
            files.iter().filter(|(n, _)| !known.contains(n)).collect();
        new.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        if self.windows.is_empty() {
            self.windows.push(WindowState {
                id: 1,
                ..Default::default()
            });
        }
        let ids: HashSet<u32> = self.windows.iter().map(|w| w.id).collect();
        let first = self.windows[0].id;
        for t in &mut self.tabs {
            if !ids.contains(&t.window) {
                t.window = first;
            }
        }
        for (name, _) in new {
            self.tabs.push(TabState {
                window: first,
                file: name.clone(),
                ..Default::default()
            });
        }
        // Drop windows with no tabs, but keep one.
        let used: HashSet<u32> = self.tabs.iter().map(|t| t.window).collect();
        let keep_first = self.windows[0].clone();
        self.windows.retain(|w| used.contains(&w.id));
        if self.windows.is_empty() {
            self.windows.push(keep_first);
        }
        for w in &mut self.windows {
            let n = self.tabs.iter().filter(|t| t.window == w.id).count();
            if w.active_tab >= n {
                w.active_tab = n.saturating_sub(1);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn t(secs: u64) -> Option<SystemTime> {
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn round_trip() {
        let mut i = Index::default();
        i.windows.push(WindowState {
            id: 1,
            x: 10,
            y: 20,
            width: 800,
            height: 600,
            maximized: false,
            active_tab: 1,
            split_first: "file:a.md".into(),
            split_second: "file:b.txt".into(),
            ..Default::default()
        });
        i.tabs.push(TabState {
            window: 1,
            file: "a.md".into(),
            caret: 5,
            folded: vec![2, 7],
            ..Default::default()
        });
        i.tabs.push(TabState {
            window: 1,
            file: "b.txt".into(),
            original: r"C:\x\b.txt".into(),
            original_unsaved: true,
            ..Default::default()
        });
        assert_eq!(Index::parse(&i.to_text()), Some(i));
        assert_eq!(Index::parse("this is [not toml"), None);
    }

    #[test]
    fn rebuilds_from_files() {
        let files = vec![("new.md".to_string(), t(30)), ("old.md".to_string(), t(10))];
        let i = Index::default().reconcile(&files);
        let names: Vec<&str> = i.tabs.iter().map(|t| t.file.as_str()).collect();
        assert_eq!(names, vec!["old.md", "new.md"]);
        assert_eq!(i.windows.len(), 1);
    }

    #[test]
    fn follows_explorer_changes() {
        let mut i = Index::default();
        i.windows.push(WindowState {
            id: 1,
            active_tab: 2,
            ..Default::default()
        });
        for f in ["a.md", "moved-to-shut.md", "c.md"] {
            i.tabs.push(TabState {
                window: 1,
                file: f.into(),
                ..Default::default()
            });
        }
        let files = vec![
            ("a.md".into(), t(1)),
            ("c.md".into(), t(2)),
            ("added.md".into(), t(3)),
        ];
        let i = i.reconcile(&files);
        let names: Vec<&str> = i.tabs.iter().map(|t| t.file.as_str()).collect();
        assert_eq!(names, vec!["a.md", "c.md", "added.md"]);
        assert_eq!(i.windows[0].active_tab, 2);
    }
}
