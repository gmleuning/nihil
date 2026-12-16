# Building and running nihil

The README is the specification. This file is about the code.

## Layout

- `crates/nihil-core`: everything that does not need Windows, with unit tests. The session
  folder (`session.rs`), its index (`index.rs`), `settings.toml` (`settings.rs` and
  `default_settings.toml`), every action and its default shortcut (`actions.rs`,
  `shortcut.rs`), Markdown display spans (`markdown.rs`), the toolbar and styles edits
  (`edit.rs`), find and replace (`find.rs`) and reading and writing files without changing
  their encoding or line endings (`textfile.rs`).
- `crates/nihil`: the Windows app, on RichEdit (`Msftedit.dll`) through `windows-sys`.
  `app.rs` holds the behaviour, `ui.rs` the main window, `render.rs` the formatted view,
  `home.rs` the start page (the session folder at a glance), `register.rs` the Default apps registration and
  `writer.rs` the background writer.
- `assets/logo`: placeholder for the logo (see its README).

## Build

On Windows, with Rust installed (https://rustup.rs):

```
cargo build --release -p nihil
```

The program is `target\release\nihil.exe`. It is a single file; copy it anywhere.
Each push also builds it on GitHub Actions; the `nihil-exe` artifact of a CI run is a
ready-made `nihil.exe`.

From Linux it cross-compiles with MinGW:

```
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64
cargo build --release --target x86_64-pc-windows-gnu -p nihil
```

## Test

```
cargo test -p nihil-core
```

These run anywhere. They cover byte-for-byte round trips of every encoding and line-ending
style, every supported and unsupported piece of Markdown syntax (the parser never changes
text, and marks are the only thing hidden), note naming, the open/shut lifecycle, crash
recovery, the index rebuilding from `open`, settings errors with line numbers, shortcut
clashes, and find and replace with `\n`.

## Command line

- `nihil.exe [files...]` opens files, as tabs in the running copy if there is one.
- `nihil.exe --register` registers with Windows (also done on first start, and from
  Settings > Register with Windows).
- `nihil.exe --unregister` removes every registry entry nihil wrote. An installer should
  run this on uninstall.

## Where things are

- Settings: `%APPDATA%\nihil\settings.toml`.
- Notes: the session folder chosen on first start, with `open`, `shut` and `index.toml`.
