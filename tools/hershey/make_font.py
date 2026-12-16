"""Builds assets/fonts/HersheyRomanDuplex.ttf from the Hershey Roman Duplex stroke data.

The Hershey fonts are centre-line strokes for pen plotters. This draws each stroke with a
round pen, merges the result into outlines and writes a TrueType font. Accented Latin
letters and a few typographic marks are added by placing small drawn accents over the
Hershey letters, since the original set only covers ASCII.

    pip install fonttools shapely
    python tools/hershey/make_font.py
"""

from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from shapely.geometry import LineString, MultiPolygon, Point, Polygon
from shapely.geometry.polygon import orient
from shapely.ops import unary_union

HERE = Path(__file__).resolve().parent
OUT = HERE.parent.parent / "assets" / "fonts" / "HersheyRomanDuplex.ttf"
FAMILY = "Hershey Roman Duplex"

S = 32  # font units per Hershey unit
BASE = 9  # Hershey y of the baseline (y grows downwards)
PEN = 1.15  # pen width, in Hershey units


def read_jhf(path):
    """Returns {char: (left, right, [strokes])}, strokes as lists of (x, y)."""
    lines = path.read_text().splitlines()
    glyphs = {}
    i = 0
    code = 32
    while i < len(lines):
        line = lines[i]
        n = int(line[5:8])
        data = line[8:]
        while len(data) < 2 * n:
            i += 1
            data += lines[i]
        pairs = [data[j : j + 2] for j in range(0, 2 * n, 2)]
        left, right = ord(pairs[0][0]) - 82, ord(pairs[0][1]) - 82
        strokes, cur = [], []
        for p in pairs[1:]:
            if p == " R":
                if cur:
                    strokes.append(cur)
                cur = []
            else:
                cur.append((ord(p[0]) - 82, ord(p[1]) - 82))
        if cur:
            strokes.append(cur)
        glyphs[chr(code)] = (left, right, strokes)
        code += 1
        i += 1
    return glyphs


def outline(strokes, dots=()):
    shapes = []
    for s in strokes:
        if len(s) == 1:
            shapes.append(Point(s[0]).buffer(PEN / 2, quad_segs=4))
        else:
            shapes.append(LineString(s).buffer(PEN / 2, quad_segs=4, cap_style="round", join_style="round"))
    for (x, y, r) in dots:
        shapes.append(Point(x, y).buffer(r, quad_segs=4))
    return unary_union(shapes) if shapes else None


def to_glyph(geom, left):
    pen = TTGlyphPen(None)
    if geom is not None and not geom.is_empty:
        polys = list(geom.geoms) if isinstance(geom, MultiPolygon) else [geom]
        for poly in polys:
            # Font coordinates: x from the left bearing, y up from the baseline.
            def tf(pt):
                return (round((pt[0] - left) * S), round((BASE - pt[1]) * S))

            ext = [tf(p) for p in poly.exterior.coords][:-1]
            holes = [[tf(p) for p in r.coords][:-1] for r in poly.interiors]
            p2 = orient(Polygon(ext, holes), sign=-1.0)  # outer clockwise, as TrueType wants
            for ring in [p2.exterior, *p2.interiors]:
                pts = list(ring.coords)[:-1]
                # Drop repeated points left by rounding.
                clean = [pts[0]]
                for q in pts[1:]:
                    if q != clean[-1]:
                        clean.append(q)
                if len(clean) < 3:
                    continue
                pen.moveTo(clean[0])
                for q in clean[1:]:
                    pen.lineTo(q)
                pen.closePath()
    return pen.glyph()


def main():
    g = read_jhf(HERE / "rowmand.jhf")

    def top(ch):
        return min(y for s in g[ch][2] for (_, y) in s)

    x_top = top("x")
    cap_top = top("H")

    def centre(ch):
        l, r, _ = g[ch]
        return (l + r) / 2

    # Accents, drawn as strokes around (cx, t), t being just above the letter.
    def acute(cx, t):
        return [[(cx - 1.5, t - 1), (cx + 1.5, t - 4)], [(cx - 0.5, t - 1), (cx + 2.5, t - 4)]], []

    def grave(cx, t):
        return [[(cx + 1.5, t - 1), (cx - 1.5, t - 4)], [(cx + 0.5, t - 1), (cx - 2.5, t - 4)]], []

    def circ(cx, t):
        return [[(cx - 3, t - 1), (cx, t - 4), (cx + 3, t - 1)]], []

    def diaer(cx, t):
        return [], [(cx - 2.5, t - 2, 1.05), (cx + 2.5, t - 2, 1.05)]

    def tilde(cx, t):
        return [[(cx - 3.5, t - 1.5), (cx - 2.5, t - 3), (cx - 1, t - 3), (cx + 1, t - 2), (cx + 2.5, t - 2), (cx + 3.5, t - 3.5)]], []

    def ring(cx, t):
        import math

        pts = [(cx + 1.8 * math.cos(a / 8 * math.pi), t - 3 + 1.8 * math.sin(a / 8 * math.pi)) for a in range(17)]
        return [pts], []

    def cedilla(cx, _t):
        return [[(cx, BASE), (cx, BASE + 1.5), (cx + 1.5, BASE + 2), (cx + 1.5, BASE + 3.2), (cx - 1.5, BASE + 3.8)]], []

    marks = {"acute": acute, "grave": grave, "circ": circ, "diaer": diaer, "tilde": tilde, "ring": ring, "cedilla": cedilla}

    def dotless(ch):
        l, r, strokes = g[ch]
        return [s for s in strokes if min(y for _, y in s) >= x_top - 0.5]

    composed = {}
    table = {
        "À": ("A", "grave"), "Á": ("A", "acute"), "Â": ("A", "circ"), "Ã": ("A", "tilde"), "Ä": ("A", "diaer"), "Å": ("A", "ring"),
        "Ç": ("C", "cedilla"), "È": ("E", "grave"), "É": ("E", "acute"), "Ê": ("E", "circ"), "Ë": ("E", "diaer"),
        "Ì": ("I", "grave"), "Í": ("I", "acute"), "Î": ("I", "circ"), "Ï": ("I", "diaer"), "Ñ": ("N", "tilde"),
        "Ò": ("O", "grave"), "Ó": ("O", "acute"), "Ô": ("O", "circ"), "Õ": ("O", "tilde"), "Ö": ("O", "diaer"),
        "Ù": ("U", "grave"), "Ú": ("U", "acute"), "Û": ("U", "circ"), "Ü": ("U", "diaer"), "Ý": ("Y", "acute"),
        "à": ("a", "grave"), "á": ("a", "acute"), "â": ("a", "circ"), "ã": ("a", "tilde"), "ä": ("a", "diaer"), "å": ("a", "ring"),
        "ç": ("c", "cedilla"), "è": ("e", "grave"), "é": ("e", "acute"), "ê": ("e", "circ"), "ë": ("e", "diaer"),
        "ì": ("ı", "grave"), "í": ("ı", "acute"), "î": ("ı", "circ"), "ï": ("ı", "diaer"), "ñ": ("n", "tilde"),
        "ò": ("o", "grave"), "ó": ("o", "acute"), "ô": ("o", "circ"), "õ": ("o", "tilde"), "ö": ("o", "diaer"),
        "ù": ("u", "grave"), "ú": ("u", "acute"), "û": ("u", "circ"), "ü": ("u", "diaer"), "ý": ("y", "acute"), "ÿ": ("y", "diaer"),
    }
    l, r, _ = g["i"]
    g["ı"] = (l, r, dotless("i"))
    for ch, (base, mark) in table.items():
        l, r, strokes = g[base]
        is_upper = base.isupper()
        t = (cap_top if is_upper else x_top) - 1.5
        extra, dots = marks[mark](centre(base), t)
        composed[ch] = (l, r, strokes + extra, dots)

    # Typographic marks made from Hershey pieces.
    def shifted(ch, dx):
        return [[(x + dx, y) for x, y in s] for s in g[ch][2]]

    l, r, _ = g["-"]
    mid = sum(y for s in g["-"][2] for _, y in s) / sum(len(s) for s in g["-"][2])
    composed["–"] = (-6, 6, [[(-5, mid), (5, mid)]], [])  # en dash
    composed["—"] = (-11, 11, [[(-10, mid), (10, mid)]], [])  # em dash
    pl, pr, _ = g["."]
    pw = pr - pl
    composed["…"] = (pl, pl + 3 * pw, g["."][2] and shifted(".", 0) + shifted(".", pw) + shifted(".", 2 * pw), [])
    composed["•"] = (-5, 5, [], [(0, mid, 2.2)])  # bullet
    for ch, src in {"‘": "'", "’": "'", "“": '"', "”": '"'}.items():
        l, r, s = g[src]
        composed[ch] = (l, r, s, [])
    composed[" "] = (*g[" "][:2], [], [])
    # Sharp s, drawn in the same doubled-stroke manner as the Hershey letters.
    sz = [
        [(-5, BASE), (-5, -6), (-4, -9), (-2, -11), (0, -12), (2, -12), (4, -11), (5, -9), (5, -7), (4, -5), (1, -4)],
        [(-4, BASE), (-4, -6), (-3, -9), (-1, -11), (2, -11)],
        [(1, -4), (4, -3), (6, -1), (7, 1), (7, 4), (6, 7), (4, 8.5), (2, 9), (-1, 9)],
        [(4, -3), (5, -1), (6, 1), (6, 4), (5, 7)],
    ]
    composed["\u00df"] = (-9, 10, sz, [])
    composed["°"] = (-4, 4, ring(0, cap_top + 4)[0], [])
    composed["×"] = (-6, 6, [[(-3.5, mid - 3.5), (3.5, mid + 3.5)], [(3.5, mid - 3.5), (-3.5, mid + 3.5)]], [])

    order = [".notdef"]
    cmap, glyf, hmtx = {}, {}, {}

    def add(name, ch, left, right, geom):
        order.append(name)
        if ch is not None:
            cmap[ord(ch)] = name
        glyf[name] = to_glyph(geom, left)
        bounds = geom.bounds if geom is not None and not geom.is_empty else None
        lsb = round((bounds[0] - left) * S) if bounds else 0
        hmtx[name] = (round((right - left) * S), lsb)

    glyf[".notdef"] = TTGlyphPen(None).glyph()
    hmtx[".notdef"] = (16 * S, 0)
    for ch, (l, r, strokes) in sorted(g.items()):
        name = "uni%04X" % ord(ch)
        add(name, ch if ch != "ı" else "ı", l, r, outline(strokes))
    for ch, (l, r, strokes, dots) in sorted(composed.items()):
        add("uni%04X" % ord(ch), ch, l, r, outline(strokes, dots))

    upm = 32 * S
    fb = FontBuilder(upm, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyf)
    fb.setupHorizontalMetrics(hmtx)
    ascent, descent = 26 * S, 10 * S
    fb.setupHorizontalHeader(ascent=ascent, descent=-descent)
    fb.setupNameTable(
        {
            "familyName": FAMILY,
            "styleName": "Regular",
            "uniqueFontIdentifier": FAMILY + " Regular nihil",
            "fullName": FAMILY,
            "psName": "HersheyRomanDuplex-Regular",
            "version": "Version 1.000",
            "copyright": "The Hershey Fonts were originally created by Dr. A. V. Hershey while working at the U. S. National Bureau of Standards. The format of the font data this was converted from was originally created by James Hurt, Cognition, Inc.",
        }
    )
    fb.setupOS2(
        sTypoAscender=ascent,
        sTypoDescender=-descent,
        sTypoLineGap=0,
        usWinAscent=ascent,
        usWinDescent=descent,
        sxHeight=round((BASE - x_top) * S),
        sCapHeight=round((BASE - cap_top) * S),
        achVendID="NIHL",
        fsType=0,
        fsSelection=0x40,  # regular
        usWeightClass=400,
        # Windows only offers a font for text whose code page it claims: Latin 1.
        ulCodePageRange1=1,
        ulUnicodeRange1=(1 << 0) | (1 << 1) | (1 << 31),
    )
    fb.setupPost()
    OUT.parent.mkdir(parents=True, exist_ok=True)
    fb.save(OUT)
    print(f"wrote {OUT} with {len(order)} glyphs")


if __name__ == "__main__":
    main()
