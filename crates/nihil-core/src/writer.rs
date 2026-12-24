//! Writes notes on a background thread, so a slow disk never pauses typing (README 5.2).
//!
//! Writes are done in order. Anything that renames or moves a note first waits for the
//! queue to drain with [`Writer::flush`], so a write never lands on a file that has moved.
//!
//! The writer remembers what each note's file held when nihil last read or wrote it. If the
//! file holds something else when a write is due, another program changed it: the write is
//! not done, and the path is reported by [`Writer::take_conflicts`] (README 5.6).

use crate::session::{atomic_write, write_temp};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::Hasher;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::SystemTime;

enum Job {
    Note(PathBuf, Vec<u8>),
    /// A file only nihil writes, such as the session index.
    Own(PathBuf, Vec<u8>),
    Barrier(Sender<()>),
}

/// What a file held when nihil last read or wrote it.
#[derive(Clone, Copy)]
struct Known {
    /// `None` if the contents could not be read, so that they never match.
    hash: Option<u64>,
    modified: Option<SystemTime>,
}

#[derive(Default)]
struct Shared {
    /// Errors not yet shown: (path, message).
    errors: Vec<(PathBuf, String)>,
    conflicts: Vec<PathBuf>,
    /// How many writes of each file are queued or being done.
    waiting: HashMap<PathBuf, usize>,
}

/// What each file held. Locked while a note is checked and replaced, which can take long on
/// a slow disk, so the window's thread must not wait for it while someone is typing.
#[derive(Default)]
struct Files(HashMap<PathBuf, Known>);

impl Files {
    /// True if the file no longer holds what nihil last read or wrote. A file whose time
    /// changed but whose contents did not (a sync program can do that) is not changed.
    fn changed_outside(&mut self, path: &Path) -> io::Result<bool> {
        let Some(known) = self.0.get_mut(path) else {
            return Ok(false);
        };
        let modified = match std::fs::metadata(path) {
            Ok(m) => m.modified().ok(),
            // A deleted note is written again, so its text is not lost.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        if known.hash.is_some() && known.modified == modified {
            return Ok(false);
        }
        if known.hash == Some(hash(&std::fs::read(path)?)) {
            known.modified = modified;
            return Ok(false);
        }
        Ok(true)
    }
}

pub struct Writer {
    tx: Sender<Job>,
    /// Only ever locked for a moment.
    shared: Arc<Mutex<Shared>>,
    files: Arc<Mutex<Files>>,
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    h.write(bytes);
    h.finish()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Writes a note unless another program changed it. `Ok(false)` means it did.
fn write_note(files: &Mutex<Files>, path: &Path, bytes: &[u8]) -> io::Result<bool> {
    let tmp = write_temp(path, bytes)?;
    // The slow part is done. Held from the check to the end of the replacement, so the
    // window never sees the new file with the old record of it.
    let mut f = files.lock().unwrap();
    match f.changed_outside(path) {
        Ok(false) => {}
        other => {
            let _ = std::fs::remove_file(&tmp);
            return other.map(|_| false);
        }
    }
    // If this fails, the temporary file stays: it holds the newest text, and is offered at
    // the next start if nihil never manages to write the note (README 5.3).
    std::fs::rename(&tmp, path)?;
    let known = Known {
        hash: Some(hash(bytes)),
        modified: modified(path),
    };
    f.0.insert(path.to_path_buf(), known);
    Ok(true)
}

impl Writer {
    pub fn start() -> Writer {
        let (tx, rx) = channel::<Job>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let files = Arc::new(Mutex::new(Files::default()));
        let (sh, fi) = (shared.clone(), files.clone());
        std::thread::Builder::new()
            .name("nihil-writer".into())
            .spawn(move || {
                for job in rx {
                    let (path, bytes, note) = match job {
                        Job::Note(path, bytes) => (path, bytes, true),
                        Job::Own(path, bytes) => (path, bytes, false),
                        Job::Barrier(done) => {
                            let _ = done.send(());
                            continue;
                        }
                    };
                    // A newer version is already queued behind this one.
                    let outdated = sh.lock().unwrap().waiting.get(&path) > Some(&1);
                    let result = if outdated {
                        Ok(true)
                    } else if note {
                        write_note(&fi, &path, &bytes)
                    } else {
                        atomic_write(&path, &bytes).map(|()| true)
                    };
                    let mut s = sh.lock().unwrap();
                    if let Some(n) = s.waiting.get_mut(&path) {
                        *n -= 1;
                        if *n == 0 {
                            s.waiting.remove(&path);
                        }
                    }
                    match result {
                        Ok(true) => {}
                        Ok(false) if s.conflicts.contains(&path) => {}
                        Ok(false) => s.conflicts.push(path),
                        Err(e) => s.errors.push((path, e.to_string())),
                    }
                }
            })
            .expect("start writer thread");
        Writer { tx, shared, files }
    }

    fn queue(&self, path: &Path, job: Job) {
        let mut s = self.shared.lock().unwrap();
        *s.waiting.entry(path.to_path_buf()).or_default() += 1;
        drop(s);
        let _ = self.tx.send(job);
    }

    /// Queues a note, which is not written over another program's changes.
    pub fn write(&self, path: PathBuf, bytes: Vec<u8>) {
        self.queue(&path.clone(), Job::Note(path, bytes));
    }

    /// Queues a file that only nihil writes.
    pub fn write_own(&self, path: PathBuf, bytes: Vec<u8>) {
        self.queue(&path.clone(), Job::Own(path, bytes));
    }

    /// Waits until every queued write has finished.
    pub fn flush(&self) {
        let (tx, rx) = channel();
        if self.tx.send(Job::Barrier(tx)).is_ok() {
            let _ = rx.recv();
        }
    }

    pub fn take_errors(&self) -> Vec<(PathBuf, String)> {
        std::mem::take(&mut self.shared.lock().unwrap().errors)
    }

    /// Notes not written because another program had changed them.
    pub fn take_conflicts(&self) -> Vec<PathBuf> {
        std::mem::take(&mut self.shared.lock().unwrap().conflicts)
    }

    /// True if the last write of this file did not reach it, for either reason above.
    pub fn failed(&self, path: &Path) -> bool {
        let s = self.shared.lock().unwrap();
        s.errors.iter().any(|(p, _)| p == path) || s.conflicts.iter().any(|p| p == path)
    }

    /// True if another program changed the file. Never waits: while a write of the file is
    /// queued or under way the answer is no, and the write itself checks.
    pub fn changed_outside(&self, path: &Path) -> bool {
        if self.shared.lock().unwrap().waiting.contains_key(path) {
            return false;
        }
        match self.files.try_lock() {
            Ok(mut f) => f.changed_outside(path).unwrap_or(false),
            Err(TryLockError::WouldBlock) => false,
            Err(e) => panic!("{e}"),
        }
    }

    /// Records what a file held when it was read. `modified` is its time from before the
    /// read, so a change made during it is noticed. `None` for `bytes` means it could not
    /// be read, and must not be written over unasked.
    pub fn note_read(&self, path: &Path, bytes: Option<&[u8]>, modified: Option<SystemTime>) {
        let known = Known {
            hash: bytes.map(hash),
            modified,
        };
        self.files
            .lock()
            .unwrap()
            .0
            .insert(path.to_path_buf(), known);
        let mut s = self.shared.lock().unwrap();
        s.conflicts.retain(|p| p != path);
    }

    pub fn renamed(&self, from: &Path, to: &Path) {
        let mut f = self.files.lock().unwrap();
        if let Some(k) = f.0.remove(from) {
            f.0.insert(to.to_path_buf(), k);
        }
    }

    pub fn forget(&self, path: &Path) {
        self.files.lock().unwrap().0.remove(path);
        let mut s = self.shared.lock().unwrap();
        s.conflicts.retain(|p| p != path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::temp_path;
    use std::fs;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nihil-writer-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn load(w: &Writer, p: &Path) {
        let m = modified(p);
        w.note_read(p, Some(&fs::read(p).unwrap()), m);
    }

    /// Writes as another program would, with a time that is sure to differ.
    fn outside(p: &Path, text: &str) {
        fs::write(p, text).unwrap();
        let f = fs::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(60))
            .unwrap();
    }

    #[test]
    fn never_writes_over_another_programs_changes() {
        let d = folder("conflict");
        let p = d.join("a.md");
        fs::write(&p, "one").unwrap();
        let w = Writer::start();
        load(&w, &p);
        assert!(!w.changed_outside(&p));

        // Changed before nihil ever wrote it.
        outside(&p, "theirs");
        assert!(w.changed_outside(&p));
        w.write(p.clone(), b"mine".to_vec());
        w.flush();
        assert!(w.failed(&p));
        assert_eq!(fs::read(&p).unwrap(), b"theirs");
        assert!(!temp_path(&p).exists());
        assert_eq!(w.take_conflicts(), [p.clone()]);

        // Once the person has chosen, the write goes through, and so do later ones.
        load(&w, &p);
        for text in ["mine", "mine, longer"] {
            w.write(p.clone(), text.into());
            w.flush();
            assert_eq!(fs::read(&p).unwrap(), text.as_bytes());
        }
        assert!(w.take_conflicts().is_empty() && w.take_errors().is_empty());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_new_time_alone_is_not_a_change() {
        let d = folder("touch");
        let p = d.join("a.md");
        fs::write(&p, "same").unwrap();
        let w = Writer::start();
        load(&w, &p);
        outside(&p, "same");
        assert!(!w.changed_outside(&p));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn deleted_notes_are_written_and_unread_ones_are_not() {
        let d = folder("deleted");
        let p = d.join("a.md");
        fs::write(&p, "one").unwrap();
        let w = Writer::start();
        load(&w, &p);
        fs::remove_file(&p).unwrap();
        w.write(p.clone(), b"back".to_vec());
        w.flush();
        assert_eq!(fs::read(&p).unwrap(), b"back");

        w.note_read(&p, None, modified(&p));
        w.write(p.clone(), b"typed into an empty tab".to_vec());
        w.flush();
        assert_eq!(fs::read(&p).unwrap(), b"back");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_failed_replacement_keeps_the_text() {
        let d = folder("failed");
        // A folder in the note's place makes the last step fail.
        let p = d.join("a.md");
        fs::create_dir_all(p.join("x")).unwrap();
        let w = Writer::start();
        w.write(p.clone(), b"text".to_vec());
        w.flush();
        assert_eq!(w.take_errors().len(), 1);
        assert_eq!(fs::read(temp_path(&p)).unwrap(), b"text");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Replacing a file can take long on a slow disk. Typing must not wait for it.
    #[test]
    fn a_slow_replacement_does_not_hold_up_the_window() {
        let w = Writer::start();
        let p = PathBuf::from("a.md");
        let _slow = w.files.lock().unwrap();
        assert!(w.take_errors().is_empty() && w.take_conflicts().is_empty());
        assert!(!w.failed(&p) && !w.changed_outside(&p));
        w.queue(&p, Job::Barrier(channel().0));
    }

    #[test]
    fn only_the_newest_version_is_written() {
        let d = folder("newest");
        let p = d.join("a.md");
        let w = Writer::start();
        for i in 0..200 {
            w.write(p.clone(), format!("{i}").into_bytes());
        }
        w.flush();
        assert_eq!(fs::read(&p).unwrap(), b"199");
        assert!(w.shared.lock().unwrap().waiting.is_empty());
        fs::remove_dir_all(&d).unwrap();
    }
}
