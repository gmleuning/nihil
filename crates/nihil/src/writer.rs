//! Writes notes on a background thread, so a slow disk never pauses typing (README 5.2).
//!
//! Writes are done in order. Anything that renames or moves a note first waits for the
//! queue to drain with [`Writer::flush`], so a write never lands on a file that has moved.

use nihil_core::session::atomic_write;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

enum Job {
    Write(PathBuf, Vec<u8>),
    Barrier(Sender<()>),
}

#[derive(Default)]
pub struct Shared {
    /// Errors not yet shown: (path, message).
    pub errors: Vec<(PathBuf, String)>,
    /// The modified time each file had right after nihil last wrote it, so a later change
    /// by another program can be told apart from our own writes.
    pub written: HashMap<PathBuf, SystemTime>,
}

pub struct Writer {
    tx: Sender<Job>,
    pub shared: Arc<Mutex<Shared>>,
}

impl Writer {
    pub fn start() -> Writer {
        let (tx, rx) = channel::<Job>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("nihil-writer".into())
            .spawn(move || {
                for job in rx {
                    match job {
                        Job::Write(path, bytes) => {
                            let result = atomic_write(&path, &bytes);
                            let mut s = sh.lock().unwrap();
                            match result {
                                Ok(()) => {
                                    if let Ok(t) =
                                        std::fs::metadata(&path).and_then(|m| m.modified())
                                    {
                                        s.written.insert(path, t);
                                    }
                                }
                                Err(e) => s.errors.push((path, e.to_string())),
                            }
                        }
                        Job::Barrier(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            })
            .expect("start writer thread");
        Writer { tx, shared }
    }

    pub fn write(&self, path: PathBuf, bytes: Vec<u8>) {
        let _ = self.tx.send(Job::Write(path, bytes));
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

    pub fn last_written(&self, path: &PathBuf) -> Option<SystemTime> {
        self.shared.lock().unwrap().written.get(path).copied()
    }

    pub fn forget(&self, path: &PathBuf) {
        self.shared.lock().unwrap().written.remove(path);
    }

    pub fn note_written(&self, path: PathBuf) {
        if let Ok(t) = std::fs::metadata(&path).and_then(|m| m.modified()) {
            self.shared.lock().unwrap().written.insert(path, t);
        }
    }
}
