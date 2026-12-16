# Logo: placeholder

The logo is not made yet. Until it is, nihil builds without an icon and Windows shows its
generic program icon in the title bar, taskbar, Explorer and Open with.

To add it, put the icon here as **`nihil.ico`**. The build picks it up automatically
(`crates/nihil/build.rs`) and uses it for the program, its windows, and the file types
nihil registers with Windows. No code changes are needed.

What the `.ico` should contain, so it looks sharp everywhere Windows shows it:

- sizes 16, 20, 24, 32, 40, 48, 64 and 256 pixels;
- 32-bit colour with transparency;
- the 256-pixel size may be stored as PNG inside the `.ico`.

Any source files for the logo (SVG, drafts) can live in this folder too.
