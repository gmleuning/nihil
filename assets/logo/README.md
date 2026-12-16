# Logo

The nihil logo is in place.

- **`logo.png`** is the original artwork (1353 × 816, a red circle above two bold black strokes).
- **`nihil.ico`** is made from it: the white background made transparent, trimmed, centred on a
  square canvas and stored at 16, 20, 24, 32, 40, 48, 64 and 256 pixels, 32-bit with transparency.

The build picks up `nihil.ico` automatically (`crates/nihil/build.rs`) and uses it for the
program, its windows, and the file types nihil registers with Windows.

To change the logo, replace `logo.png` and regenerate the icon, for example with ImageMagick:

```
magick logo.png -fuzz 8% -transparent white -trim +repage -background none -gravity center ^
  -extent "%[fx:max(w,h)*1.04]x%[fx:max(w,h)*1.04]" square.png
magick square.png -define icon:auto-resize=256,64,48,40,32,24,20,16 nihil.ico
```
