//! A short record of each crash, beside the settings file.
//!
//! It names only the time, the build and the place in the code. The message of a panic is
//! left out on purpose, because it can quote the text of a note.

use crate::win::human_time;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The log starts over at this size.
const MAX_BYTES: u64 = 64 * 1024;

/// Costs nothing until nihil crashes.
pub fn log_to(path: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let _ = append(&path, &place);
    }));
}

fn append(path: &Path, place: &str) -> std::io::Result<()> {
    let full = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES);
    let built = std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|m| m.modified())
        .ok();
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!full)
        .truncate(full)
        .open(path)?;
    writeln!(
        f,
        "{}  nihil {} (program file dated {}) crashed at {place}",
        human_time(Some(SystemTime::now())),
        env!("CARGO_PKG_VERSION"),
        human_time(built),
    )?;
    f.sync_all()
}
