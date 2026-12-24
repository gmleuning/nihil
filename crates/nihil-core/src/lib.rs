//! The parts of nihil that do not depend on Windows, so they can be tested anywhere:
//! the session folder, the settings file, Markdown display spans, find and replace,
//! formatting edits, and reading and writing text files without changing them.
//!
//! The Windows app (`crates/nihil`) is a thin layer over this crate.

pub mod actions;
pub mod edit;
pub mod find;
pub mod index;
pub mod markdown;
pub mod menus;
pub mod restyle;
pub mod session;
pub mod settings;
pub mod settings_edit;
pub mod shortcut;
pub mod textfile;
pub mod utf16;
pub mod writer;
