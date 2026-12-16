//! The session folder (README section 5): every tab is a real file.
//!
//! ```text
//! <session folder>/
//!   open/    one file per open tab
//!   shut/    every note whose tab was closed; a flat dump, never sorted
//!   index.toml
//! ```

use crate::markdown;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const OPEN: &str = "open";
pub const SHUT: &str = "shut";
pub const INDEX: &str = "index.toml";
const TEMP_SUFFIX: &str = ".nihil-tmp";

/// A local date and time, used to name new notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

impl Stamp {
    /// `2026-12-16 0934`: sorts in order in Explorer.
    pub fn format(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute
        )
    }
}

/// Length of `YYYY-MM-DD HHMM`.
const STAMP_LEN: usize = 15;

/// The date-and-time prefix of a note's file name, if it has one.
pub fn stamp_prefix(file_name: &str) -> Option<&str> {
    let b = file_name.as_bytes();
    if b.len() < STAMP_LEN {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| r.into_iter().all(|i| b[i].is_ascii_digit());
    let ok = digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b' '
        && digits(11..15);
    let after_ok = b.len() == STAMP_LEN || b[STAMP_LEN] == b' ' || b[STAMP_LEN] == b'.';
    (ok && after_ok).then(|| &file_name[..STAMP_LEN])
}

fn split_ext(file_name: &str) -> (&str, &str) {
    match file_name.rfind('.') {
        Some(i) if i > 0 => (&file_name[..i], &file_name[i..]),
        _ => (file_name, ""),
    }
}

/// True for a note still named by date and time alone.
pub fn is_stamp_only(file_name: &str) -> bool {
    let (stem, _) = split_ext(file_name);
    stamp_prefix(stem).is_some_and(|p| p.len() == stem.len())
}

/// The name shown on a tab: the file name without the date part (README section 4).
/// A note with no words yet shows its time, since that is all its name holds.
pub fn tab_label(file_name: &str) -> String {
    let (stem, ext) = split_ext(file_name);
    match stamp_prefix(stem) {
        Some(p) if p.len() == stem.len() => format!("{}{ext}", &stem[11..]),
        Some(p) => format!("{}{ext}", stem[p.len()..].trim_start()),
        None => file_name.to_string(),
    }
}

/// Words for a note's name, from its first line: Markdown marks and characters Windows
/// does not allow in file names are left out, and the result is cut to `max_chars`.
pub fn name_words(text: &str, max_chars: usize) -> String {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let doc = markdown::parse(first);
    let mut readable = markdown::readable_text(first, &doc);
    // List and task markers are visible text in the formatted view, but are not words.
    let trimmed = readable.trim_start();
    let marker = markdown::list_marker_len(trimmed);
    if marker > 0 {
        let rest = trimmed[marker..].trim_start();
        let rest = rest
            .strip_prefix("[ ]")
            .or_else(|| rest.strip_prefix("[x]"))
            .or_else(|| rest.strip_prefix("[X]"))
            .unwrap_or(rest);
        readable = rest.to_string();
    }
    let cleaned: String = readable
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let mut out = String::new();
    for w in words {
        let extra = if out.is_empty() { 0 } else { 1 } + w.chars().count();
        if out.chars().count() + extra > max_chars {
            if out.is_empty() {
                out = w.chars().take(max_chars).collect();
            }
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    // Windows does not allow names that end in a dot or a space.
    out.trim_end_matches(['.', ' ']).to_string()
}

/// Writes a file safely: to a temporary file beside it, flushed to disk, then renamed over
/// the original in one step (README 5.3). A crash at any point leaves the old version.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = temp_path(path);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    // On Windows, std::fs::rename uses MoveFileExW with MOVEFILE_REPLACE_EXISTING.
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// `.name.ext.nihil-tmp` beside the file.
pub fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}{TEMP_SUFFIX}"))
}

fn is_temp(name: &str) -> bool {
    name.ends_with(TEMP_SUFFIX)
}

/// A note in the session folder, for the session manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub open: Vec<Entry>,
    pub shut: Vec<Entry>,
}

impl Listing {
    pub fn total_size(&self) -> u64 {
        self.open.iter().chain(&self.shut).map(|e| e.size).sum()
    }
}

/// A temporary file left by a write that did not finish, newer than its note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    pub note: PathBuf,
    pub temp: PathBuf,
}

#[derive(Clone, Debug)]
pub struct SessionFolder {
    pub root: PathBuf,
}

impl SessionFolder {
    pub fn new(root: impl Into<PathBuf>) -> SessionFolder {
        SessionFolder { root: root.into() }
    }

    pub fn open_dir(&self) -> PathBuf {
        self.root.join(OPEN)
    }

    pub fn shut_dir(&self) -> PathBuf {
        self.root.join(SHUT)
    }

    pub fn index_path(&self) -> PathBuf {
        self.root.join(INDEX)
    }

    pub fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(self.open_dir())?;
        fs::create_dir_all(self.shut_dir())
    }

    pub fn is_in_open(&self, path: &Path) -> bool {
        path.parent() == Some(self.open_dir().as_path())
    }

    pub fn is_in_shut(&self, path: &Path) -> bool {
        path.parent() == Some(self.shut_dir().as_path())
    }

    /// A name not used in `open` or `shut`: `stem.ext`, then `stem 2.ext`, `stem 3.ext`...
    pub fn unique_name(&self, stem: &str, ext: &str, ignore: Option<&Path>) -> String {
        let taken = |name: &str| {
            [self.open_dir(), self.shut_dir()].iter().any(|d| {
                let p = d.join(name);
                Some(p.as_path()) != ignore && p.exists()
            })
        };
        let first = format!("{stem}{ext}");
        if !taken(&first) {
            return first;
        }
        (2..)
            .map(|n| format!("{stem} {n}{ext}"))
            .find(|n| !taken(n))
            .unwrap()
    }

    /// Creates a new, empty note in `open` (README 5.1: Ctrl+N creates the file at once).
    pub fn create_note(&self, stamp: Stamp) -> io::Result<PathBuf> {
        self.ensure()?;
        let name = self.unique_name(&stamp.format(), ".md", None);
        let path = self.open_dir().join(name);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(path)
    }

    /// Gives a note its words the first time its first line is written. Does nothing to a
    /// note that already has words, or whose first line is still empty.
    pub fn name_if_unnamed(
        &self,
        path: &Path,
        text: &str,
        max_chars: usize,
    ) -> io::Result<Option<PathBuf>> {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return Ok(None);
        };
        if !is_stamp_only(&name) {
            return Ok(None);
        }
        self.rename_to_first_line(path, text, max_chars)
            .map(|p| (p.as_path() != path).then_some(p))
    }

    /// Renames a note to match its current first line, keeping its date and time
    /// (README 5.1: Ctrl+S on a note). Returns the new path (possibly unchanged).
    pub fn rename_to_first_line(
        &self,
        path: &Path,
        text: &str,
        max_chars: usize,
    ) -> io::Result<PathBuf> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = split_ext(&name);
        let Some(stamp) = stamp_prefix(stem) else {
            return Ok(path.to_path_buf());
        };
        let words = name_words(text, max_chars);
        let new_stem = if words.is_empty() {
            stamp.to_string()
        } else {
            format!("{stamp} {words}")
        };
        if new_stem == stem {
            return Ok(path.to_path_buf());
        }
        let new_name = self.unique_name(&new_stem, ext, Some(path));
        let new_path = path.with_file_name(new_name);
        if new_path != path {
            fs::rename(path, &new_path)?;
            let _ = fs::remove_file(temp_path(path));
        }
        Ok(new_path)
    }

    fn move_to(&self, path: &Path, dir: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = split_ext(&name);
        let mut target = dir.join(&name);
        let mut n = 2;
        while target.exists() {
            target = dir.join(format!("{stem} {n}{ext}"));
            n += 1;
        }
        fs::rename(path, &target)?;
        Ok(target)
    }

    /// Closing a tab moves its file to `shut`.
    pub fn shut(&self, path: &Path) -> io::Result<PathBuf> {
        self.move_to(path, &self.shut_dir())
    }

    /// Reopening moves a shut note back to `open`.
    pub fn reopen(&self, path: &Path) -> io::Result<PathBuf> {
        self.move_to(path, &self.open_dir())
    }

    /// A working copy in `open` for a file that lives elsewhere (README 5.5), named after
    /// the original.
    pub fn create_working_copy(&self, original: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
        self.ensure()?;
        let name = original
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file.txt".into());
        let (stem, ext) = split_ext(&name);
        let unique = self.unique_name(stem, ext, None);
        let path = self.open_dir().join(unique);
        atomic_write(&path, bytes)?;
        Ok(path)
    }

    fn entries(dir: &Path) -> io::Result<Vec<Entry>> {
        let mut v = Vec::new();
        let rd = match fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(v),
            Err(e) => return Err(e),
        };
        for e in rd {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let md = match e.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if !md.is_file() || is_temp(&name) {
                continue;
            }
            v.push(Entry {
                path: e.path(),
                name,
                size: md.len(),
                modified: md.modified().ok(),
            });
        }
        Ok(v)
    }

    /// Everything in the session folder, as it is on disk now.
    pub fn list(&self) -> io::Result<Listing> {
        let mut open = Self::entries(&self.open_dir())?;
        let mut shut = Self::entries(&self.shut_dir())?;
        open.sort_by(|a, b| a.name.cmp(&b.name));
        shut.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        Ok(Listing { open, shut })
    }

    /// Temporary files left by a write that did not finish (README 5.3). Ones newer than
    /// their note (or whose note is gone) are returned to offer as the recovered version;
    /// stale ones are removed, since the note already holds a later write.
    pub fn find_recoveries(&self) -> Vec<Recovery> {
        let mut out = Vec::new();
        for dir in [self.open_dir(), self.shut_dir()] {
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Some(note_name) = name
                    .strip_suffix(TEMP_SUFFIX)
                    .and_then(|n| n.strip_prefix('.'))
                else {
                    continue;
                };
                let note = dir.join(note_name);
                let temp = e.path();
                let tmod = e.metadata().and_then(|m| m.modified()).ok();
                let nmod = fs::metadata(&note).and_then(|m| m.modified()).ok();
                let newer = match (tmod, nmod) {
                    (Some(t), Some(n)) => t > n,
                    (_, None) => true,
                    _ => false,
                };
                let empty = fs::metadata(&temp).map(|m| m.len() == 0).unwrap_or(true);
                if newer && !empty {
                    out.push(Recovery { note, temp });
                } else {
                    let _ = fs::remove_file(&temp);
                }
            }
        }
        out
    }

    /// Accepts a recovered version: it replaces the note.
    pub fn accept_recovery(r: &Recovery) -> io::Result<()> {
        fs::rename(&r.temp, &r.note)
    }

    /// Declines a recovered version: it is kept beside the note under a visible name, never
    /// deleted, so nothing is lost.
    pub fn keep_recovery_aside(r: &Recovery) -> io::Result<PathBuf> {
        let name = r
            .note
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = split_ext(&name);
        let dir = r.note.parent().unwrap_or(Path::new("."));
        let mut target = dir.join(format!("{stem} (recovered){ext}"));
        let mut n = 2;
        while target.exists() {
            target = dir.join(format!("{stem} (recovered {n}){ext}"));
            n += 1;
        }
        fs::rename(&r.temp, &target)?;
        Ok(target)
    }
}

/// True if `folder` is inside Windows' temporary folder, which Storage Sense can empty
/// (README 5.4). `temp_dirs` are the temporary folders to check against.
pub fn is_inside_temp(folder: &Path, temp_dirs: &[PathBuf]) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let f = norm(folder);
    temp_dirs.iter().any(|t| {
        let t = norm(t);
        !t.is_empty() && (f == t || f.starts_with(&format!("{t}\\")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "nihil-test-{}-{}",
            std::process::id(),
            rand_suffix()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn rand_suffix() -> u128 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    const STAMP: Stamp = Stamp {
        year: 2026,
        month: 12,
        day: 16,
        hour: 9,
        minute: 34,
    };

    #[test]
    fn names() {
        assert_eq!(STAMP.format(), "2026-12-16 0934");
        assert!(is_stamp_only("2026-12-16 0934.md"));
        assert!(!is_stamp_only("2026-12-16 0934 shopping list.md"));
        assert_eq!(
            tab_label("2026-12-16 0934 shopping list.md"),
            "shopping list.md"
        );
        assert_eq!(tab_label("2026-12-16 0934.md"), "0934.md");
        assert_eq!(tab_label("notes.txt"), "notes.txt");
        assert_eq!(name_words("# Shopping **list**\nmore", 40), "Shopping list");
        assert_eq!(name_words("\n\n- [ ] buy milk", 40), "buy milk");
        assert_eq!(name_words("a/b: c?", 40), "a b c");
        assert_eq!(name_words("one two three four", 9), "one two");
        assert_eq!(name_words("supercalifragilistic", 5), "super");
        assert_eq!(name_words("ends with dots...", 40), "ends with dots");
        assert_eq!(name_words("한국어 메모", 40), "한국어 메모");
    }

    #[test]
    fn note_lifecycle() {
        let root = tmp();
        let s = SessionFolder::new(&root);
        let p = s.create_note(STAMP).unwrap();
        assert_eq!(p.file_name().unwrap(), "2026-12-16 0934.md");
        let p2 = s.create_note(STAMP).unwrap();
        assert_eq!(p2.file_name().unwrap(), "2026-12-16 0934 2.md");

        // Words are taken once, from the first line.
        atomic_write(&p, b"Shopping list\nmilk").unwrap();
        let named = s
            .name_if_unnamed(&p, "Shopping list\nmilk", 40)
            .unwrap()
            .unwrap();
        assert_eq!(
            named.file_name().unwrap(),
            "2026-12-16 0934 Shopping list.md"
        );
        assert_eq!(s.name_if_unnamed(&named, "Groceries", 40).unwrap(), None);
        // Ctrl+S renames to the current first line.
        let renamed = s
            .rename_to_first_line(&named, "Groceries\nmilk", 40)
            .unwrap();
        assert_eq!(renamed.file_name().unwrap(), "2026-12-16 0934 Groceries.md");
        assert_eq!(fs::read_to_string(&renamed).unwrap(), "Shopping list\nmilk");

        // Shut and reopen.
        let shut = s.shut(&renamed).unwrap();
        assert!(s.is_in_shut(&shut));
        let reopened = s.reopen(&shut).unwrap();
        assert!(s.is_in_open(&reopened));

        // Names already taken in shut get a number.
        let shut2 = s.shut(&reopened).unwrap();
        let p3 = s.create_note(STAMP).unwrap();
        let r3 = s.rename_to_first_line(&p3, "Groceries", 40).unwrap();
        assert_eq!(r3.file_name().unwrap(), "2026-12-16 0934 Groceries 2.md");
        assert!(shut2.exists());

        let listing = s.list().unwrap();
        assert_eq!(listing.open.len(), 2);
        assert_eq!(listing.shut.len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn working_copies_and_recovery() {
        let root = tmp();
        let s = SessionFolder::new(root.join("session"));
        let wc = s
            .create_working_copy(Path::new("/elsewhere/todo.txt"), b"x")
            .unwrap();
        assert_eq!(wc.file_name().unwrap(), "todo.txt");
        let wc2 = s
            .create_working_copy(Path::new("/other/todo.txt"), b"y")
            .unwrap();
        assert_eq!(wc2.file_name().unwrap(), "todo 2.txt");

        // A leftover temp newer than its note is offered; never deleted when declined.
        let tmpf = temp_path(&wc);
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&tmpf, b"newer").unwrap();
        let rec = s.find_recoveries();
        assert_eq!(
            rec,
            vec![Recovery {
                note: wc.clone(),
                temp: tmpf.clone()
            }]
        );
        let aside = SessionFolder::keep_recovery_aside(&rec[0]).unwrap();
        assert_eq!(fs::read(&aside).unwrap(), b"newer");
        assert_eq!(fs::read(&wc).unwrap(), b"x");
        // Temp files never show up as notes.
        fs::write(temp_path(&wc2), b"").unwrap();
        assert!(s
            .list()
            .unwrap()
            .open
            .iter()
            .all(|e| !e.name.contains("nihil-tmp")));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn temp_folder_check() {
        let temps = vec![PathBuf::from(r"C:\Users\me\AppData\Local\Temp")];
        assert!(is_inside_temp(
            Path::new(r"C:\Users\me\AppData\Local\Temp\nihil"),
            &temps
        ));
        assert!(is_inside_temp(
            Path::new(r"c:\users\me\appdata\local\temp"),
            &temps
        ));
        assert!(!is_inside_temp(
            Path::new(r"C:\Users\me\AppData\Local\Temporary"),
            &temps
        ));
        assert!(!is_inside_temp(Path::new(r"C:\Users\me\nihil"), &temps));
    }
}
