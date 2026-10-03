"""Draws the game's DISPLAY face -- the hand the titles are written in --
from the body face, by rule.

    python tools/draw_display_font.py              # writes assets/fonts/display.png
    python tools/draw_display_font.py --specimen out.png [--body]

The owner's words were "make the font look handwritten and old". The body
face (`assets/fonts/primitive.png`, 6x9) has to stay clean at the note
size on a phone, so the hand goes where there is room for it: a second
face, twice the resolution, that the titles and headings are drawn in
(`engine::font::display_glyph`). Its cell stands on exactly the same
footprint as a body cell -- one body pixel is two display pixels -- so the
advance, every width the interface measures, and every hit test are the
body face's to the pixel; only the picture inside the quad is finer.

## The rules, and what each is for

A letter here is the body letter *written again with a broad pen*, which
is what an old hand is:

* **The nib.** A broad pen held at an angle draws its downstrokes thick
  and its cross-strokes thin. Every body pixel becomes a 2x2 block if the
  stroke through it runs up and down or down to the right, and a single
  hairline row if it runs across -- the top row of a bar at the top or in
  the middle, the bottom row of one on the baseline, which is where a pen
  drawing that bar sits. A stroke up to the right (`/`) is a hairline too:
  the nib is edge-on to it.
* **The slant.** Every row is pushed right by how far it is above the
  baseline, a pixel for every eight: a hand leans forward. Every letter
  leans by the same amount, so the gap between two of them is the gap the
  body face has, and nothing touches that did not.
* **The wander.** Each letter sits a pixel up or down off the line, by a
  hash of the letter rather than at random -- so `PRIMITIVE` is the same
  every time it is drawn, and two letters that are the same are drawn the
  same, as a scribe's would be.
* **The pen's entry.** The top of a downstroke gets the small wedge to its
  left that a pen makes landing on the page; the foot of a downstroke on
  the baseline gets the hairline flick to its right that it makes leaving.
* **Wear.** One pixel in sixteen along the outside of a thick stroke is
  missing, by hash: ink that did not take on old paper. Never a pixel that
  is the only thing joining a stroke, so a letter is never broken.

## Rejected

* **A hand drawn from scratch.** 211 letters in four alphabets, each
  already checked against the faults `engine/font.rs` lists. Drawn again by
  hand at twice the size, every one of those faults is back on the table;
  derived by rule, `Е` and `E` cannot come out in two hands.
* **A downloaded open-licence script face.** None covers Latin, Cyrillic
  with `ёйщъ` and Polish on this grid, and this grid is the interface's
  arithmetic (`engine/font.rs`, "Proportional widths").
* **Smoothing the 2x with Scale2x.** It rounds every corner the same way,
  which reads as a soft monospace -- the opposite of a pen, which is all
  contrast.

Drawn here, so it is under the repository's own asset licence
(`LICENSE-ASSETS`).
"""
import sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BODY = ROOT / "assets" / "fonts" / "primitive.png"
DISPLAY = ROOT / "assets" / "fonts" / "display.png"
ORDER = (" !\"#$%&'()*+,-./0123456789:;<=>?@"
         "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`"
         "abcdefghijklmnopqrstuvwxyz{|}~"
         "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгдежзийклмнопрстуфхцчшщъыьэюяёĄąĆćĘęŁłŃńÓóŚśŹźŻż"
         "—–№«»…°")
# The body cell, and the display cell: the body's at twice the
# resolution, with one pixel of margin all round for the slant and the
# wander to move into. Must match `engine::font::DISPLAY_*`.
W, H, COLS = 6, 9, 16
DW, DH, MARGIN = 14, 20, 1
BASELINE = 14  # display rows above the baseline: the body's 7, doubled
SLANT = 8      # rows per pixel of lean


def read_body(im, i):
    cx, cy = (i % COLS) * W, (i // COLS) * H
    return [[im.getpixel((cx + x, cy + y))[3] > 0 for x in range(W)] for y in range(H)]


def lit(g, y, x):
    return 0 <= y < len(g) and 0 <= x < len(g[0]) and g[y][x]


def stable_hash(text):
    """FNV-1a over the UTF-8 -- the same answer on every machine and in
    every Python, which `hash()` is not."""
    h = 2166136261
    for b in text.encode("utf-8"):
        h = ((h ^ b) * 16777619) & 0xFFFFFFFF
    return h


def nib(g):
    """The body letter written with a broad pen, at twice the size."""
    out = [[False] * (2 * W) for _ in range(2 * H)]

    def put(y, x):
        if 0 <= y < 2 * H and 0 <= x < 2 * W:
            out[y][x] = True

    for y in range(H):
        for x in range(W):
            if not g[y][x]:
                continue
            up, down = lit(g, y - 1, x), lit(g, y + 1, x)
            left, right = lit(g, y, x - 1), lit(g, y, x + 1)
            # '\' runs: up-left or down-right. '/' runs: up-right or down-left.
            back = lit(g, y - 1, x - 1) or lit(g, y + 1, x + 1)
            fore = lit(g, y - 1, x + 1) or lit(g, y + 1, x - 1)
            vertical = up or down
            if vertical or back or not (left or right or fore):
                # A downstroke, a '\', or a dot: the full width of the nib.
                for dy in (0, 1):
                    for dx in (0, 1):
                        put(2 * y + dy, 2 * x + dx)
            elif left or right:
                # A cross-stroke: one hairline row, on the side the pen
                # rides -- the bottom on the baseline row, the top elsewhere.
                row = 2 * y + 1 if y == BASELINE // 2 - 1 else 2 * y
                put(row, 2 * x)
                put(row, 2 * x + 1)
            else:
                # Only a '/' through it: a hairline on the anti-diagonal.
                put(2 * y, 2 * x + 1)
                put(2 * y + 1, 2 * x)
    # A hairline that runs into a thick stroke beside it must meet it: a
    # bar whose row is the bottom one of the stem's block already does;
    # one on the top row does too. Nothing to mend.
    return out


def entries_and_exits(g2, body):
    """The wedge where a downstroke starts, the flick where it ends."""
    h, w = len(g2), len(g2[0])
    add = []
    for x in range(w - 1):
        for y in range(h):
            # Top of a thick downstroke: lit here and to the right, and
            # below both, with nothing above. The wedge goes up-left.
            if g2[y][x] and g2[y][x + 1] and y + 1 < h and g2[y + 1][x] and g2[y + 1][x + 1] \
                    and not lit(g2, y - 1, x) and not lit(g2, y - 1, x + 1) \
                    and x >= 1 and not lit(g2, y, x - 1) and not lit(g2, y + 1, x - 1) \
                    and not lit(g2, y - 1, x - 1) and not lit(g2, y + 2, x - 1):
                add.append((y, x - 1))
                break
    # The flick: the foot of a downstroke standing on the baseline, with
    # air to its right, gets a hairline pixel there, one row up.
    base = BASELINE - 1
    for x in range(w - 2):
        if lit(g2, base, x) and lit(g2, base, x + 1) and lit(g2, base - 1, x + 1) \
                and not lit(g2, base, x + 2) and not lit(g2, base - 1, x + 2) \
                and not lit(g2, base - 2, x + 2) and not lit(g2, base + 1, x + 2) \
                and x + 2 < 2 * (W - 1):
            add.append((base - 1, x + 2))
    for y, x in add:
        g2[y][x] = True
    return g2


def wear(g2, seed):
    """A pixel in sixteen off the outside of a thick stroke."""
    h, w = len(g2), len(g2[0])
    for y in range(h):
        for x in range(w):
            if not g2[y][x]:
                continue
            if stable_hash(f"{seed}:{y}:{x}") % 16:
                continue
            # Only an edge pixel with a partner beside it in the stroke and
            # air on its other side -- taking it leaves a stroke one pixel
            # thinner there, never a gap.
            for (dy, dx) in ((0, 1), (0, -1), (1, 0), (-1, 0)):
                if lit(g2, y + dy, x + dx) and not lit(g2, y - dy, x - dx) \
                        and lit(g2, y + dy - dx, x + dx - dy) == lit(g2, y - dx, x - dy) \
                        and sum(lit(g2, y + a, x + b) for a in (-1, 0, 1) for b in (-1, 0, 1)) >= 5:
                    g2[y][x] = False
                    break
    return g2


def place(g2, ch):
    """Into the display cell: leaned, wandered, inside the margin."""
    cell = [[False] * DW for _ in range(DH)]
    h = stable_hash(ch)
    wander = (0, 0, -1, 1, 0, 0, 1, -1, 0)[h % 9] if ch.isalpha() else 0
    for y in range(len(g2)):
        lean = max(0, (BASELINE - y + 3) // SLANT) if y < BASELINE else 0
        for x in range(len(g2[0])):
            if not g2[y][x]:
                continue
            cy, cx = y + MARGIN + wander, x + MARGIN + lean
            if 0 <= cy < DH and 0 <= cx < DW:
                cell[cy][cx] = True
    return cell


def display_glyph(body_im, i, ch):
    g = read_body(body_im, i)
    if ch == " ":
        return [[False] * DW for _ in range(DH)]
    g2 = nib(g)
    if ch.isalpha() or ch.isdigit():
        g2 = entries_and_exits(g2, g)
        g2 = wear(g2, ch)
    return place(g2, ch)


def build():
    body = Image.open(BODY).convert("RGBA")
    rows = (len(ORDER) + COLS - 1) // COLS
    out = Image.new("RGBA", (COLS * DW, rows * DH), (0, 0, 0, 0))
    for i, ch in enumerate(ORDER):
        cell = display_glyph(body, i, ch)
        ox, oy = (i % COLS) * DW, (i // COLS) * DH
        for y in range(DH):
            for x in range(DW):
                if cell[y][x]:
                    out.putpixel((ox + x, oy + y), (255, 255, 255, 255))
    return out


def specimen(path, body_too):
    lines = [
        "PRIMITIVE  The Stone Age to the Iron Age",
        "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG",
        "the quick brown fox jumps over the lazy dog 0123456789",
        "СЪЕШЬ ЖЕ ЕЩЁ ЭТИХ МЯГКИХ ФРАНЦУЗСКИХ БУЛОК",
        "съешь же ещё этих мягких французских булок, да выпей чаю",
        "ZAŻÓŁĆ GĘŚLĄ JAŹŃ  zażółć gęślą jaźń",
        "НАСТРОЙКИ  ГРАФИКА  ПАУЗА  ОДИНОЧНАЯ ИГРА",
    ]
    index = {ch: i for i, ch in enumerate(ORDER)}
    sheet = Image.open(DISPLAY).convert("RGBA")
    body = Image.open(BODY).convert("RGBA")
    pitch = 2 * W
    line_h = DH + 6
    width = max(len(s) for s in lines) * pitch + 16
    height = len(lines) * line_h * (2 if body_too else 1) + 12
    out = Image.new("RGBA", (width, height), (40, 32, 26, 255))
    y0 = 6
    for text in lines:
        for col, ch in enumerate(text):
            if ch == " " or ch not in index:
                continue
            i = index[ch]
            ox, oy = (i % COLS) * DW, (i // COLS) * DH
            for y in range(DH):
                for x in range(DW):
                    if sheet.getpixel((ox + x, oy + y))[3]:
                        out.putpixel((8 + col * pitch + x - MARGIN, y0 + y), (246, 232, 196, 255))
        y0 += line_h
        if body_too:
            for col, ch in enumerate(text):
                if ch == " " or ch not in index:
                    continue
                g = read_body(body, index[ch])
                for y in range(H):
                    for x in range(W):
                        if g[y][x]:
                            for a in (0, 1):
                                for b in (0, 1):
                                    out.putpixel((8 + col * pitch + 2 * x + b, y0 + MARGIN + 2 * y + a), (170, 160, 140, 255))
            y0 += line_h
    out = out.resize((out.width * 3, out.height * 3), Image.NEAREST)
    out.save(path)


if __name__ == "__main__":
    if "--specimen" in sys.argv:
        specimen(sys.argv[sys.argv.index("--specimen") + 1], "--body" in sys.argv)
    else:
        build().save(DISPLAY)
        print("drew", DISPLAY)
