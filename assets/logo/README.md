# Logo

The nihil logo is in place.

- **`logo.png`** is the original artwork (1353 × 816, a red circle above two bold black strokes).
- **`nihil.ico`** is made from it: the white background made transparent, trimmed, centred on a
  square canvas and stored at 16, 20, 24, 32, 40, 48, 64 and 256 pixels, 32-bit with transparency.

- **`file.ico`** is the red circle alone, cut from the same artwork. It is the icon of files
  nihil opens (the file types it registers with Windows), so they look different from the
  program itself.
- **`home-light.png`** and **`home-dark.png`** are the NIHIL logotype for the top of the start
  page: black letters for light themes, white for dark, on a transparent background. They come
  from **`logotype-mask.png`** (white letters on black, 461 × 240), itself made from a
  photograph of the lettering:

  ```
  magick logotype.jpg -colorspace gray -blur 0x2 -level 25%,75% -negate -trim +repage ^
    -bordercolor black -border 60 -resize x240 -depth 8 logotype-mask.png
  magick logotype-mask.png -background black -alpha shape -define png:color-type=6 home-light.png
  magick logotype-mask.png -background white -alpha shape -define png:color-type=6 home-dark.png
  ```

The build picks up `nihil.ico` (icon resource 1: the program and its windows) and
`file.ico` (icon resource 2: registered file types) automatically (`crates/nihil/build.rs`).

To change the logo, replace `logo.png` and regenerate the icon, for example with ImageMagick:

```
magick logo.png -fuzz 8% -transparent white -trim +repage -background none -gravity center ^
  -extent "%[fx:max(w,h)*1.04]x%[fx:max(w,h)*1.04]" square.png
magick square.png -define icon:auto-resize=256,64,48,40,32,24,20,16 nihil.ico
```
