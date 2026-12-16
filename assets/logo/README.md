# Logo

The nihil logo is in place.

- **`logo.png`** is the original artwork (1353 × 816, a red circle above two bold black strokes).
- **`nihil.ico`** is made from it: the white background made transparent, trimmed, centred on a
  square canvas and stored at 16, 20, 24, 32, 40, 48, 64 and 256 pixels, 32-bit with transparency.

- **`file.ico`** is the red circle alone, cut from the same artwork. It is the icon of files
  nihil opens (the file types it registers with Windows), so they look different from the
  program itself.
- **`home-light.png`** and **`home-dark.png`** are the artwork at 480 pixels wide on a
  transparent background, for the top of the start page; the dark one has white strokes.

The build picks up `nihil.ico` (icon resource 1: the program and its windows) and
`file.ico` (icon resource 2: registered file types) automatically (`crates/nihil/build.rs`).

To change the logo, replace `logo.png` and regenerate the icon, for example with ImageMagick:

```
magick logo.png -fuzz 8% -transparent white -trim +repage -background none -gravity center ^
  -extent "%[fx:max(w,h)*1.04]x%[fx:max(w,h)*1.04]" square.png
magick square.png -define icon:auto-resize=256,64,48,40,32,24,20,16 nihil.ico
```
