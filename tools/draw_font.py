"""Gives the game's 6x9 pixel font its book-hand: serifed arms on the
capitals, flagged ascenders and footed descenders on the small letters.

    python tools/draw_font.py            # rewrites assets/fonts/primitive.png
    python tools/draw_font.py --specimen out.png

**Why rules and not a fresh drawing.** The font has 211 cells in four
alphabets, and every one of them was already checked against the
faults `engine/font.rs` lists (ink in the gap column, a Polish letter a
pixel off its line, a borrowed Cyrillic A). Redrawing all of them by
hand at five in the morning is how those faults come back. A rule says
in one place what "old-book" means in five pixels, and applies it to
every letter that has the shape it names -- so `E` and `Е`, `T` and `Т`
cannot come out in two styles.

**Why these rules, and only these.** A capital is five pixels wide and
the sixth column is the gap, so an outward serif on a stem at either
edge has nowhere to go; inward ones fill the counter and turn `H` into a
blot. What *does* fit, and what carries the flavour of a printed page,
is the terminal: the arm of an `E`, `T`, `F`, `L`, `Z`, `Г`, `Т`, `Е`
turned down or up at its tip, the way a chiselled or inked stroke ends.
`T` stands on a slab. On the small letters, the tops of ascenders get the flag a pen leaves
(`d`, `b`'s bowl side is a stem at the edge so it cannot), and
descenders get a foot (`p`, `q`, `р`). Counters, x-height and every
letter's width are untouched, so nothing gets harder to read at the
NOTE size on a phone -- the test that holds every string in the game to
the font, and the layout tests, see the same cells they always did.

Rejected: a downloaded open-licence pixel font. None of the OFL/CC0
pixel faces with old-style letterforms covers Latin, Cyrillic with
`ёйщъ` *and* Polish at a six-pixel advance, and changing the advance
breaks every layout in the game (see "Proportional widths" in
`engine/font.rs`). A face drawn here keeps the grid.
"""
import sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SHEET = ROOT / "assets" / "fonts" / "primitive.png"
ORDER = (" !\"#$%&'()*+,-./0123456789:;<=>?@"
         "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`"
         "abcdefghijklmnopqrstuvwxyz{|}~"
         "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгдежзийклмнопрстуфхцчшщъыьэюяёĄąĆćĘęŁłŃńÓóŚśŹźŻż"
         "—–№«»…°")
W, H, COLS = 6, 9, 16


def read(im, i):
    cx, cy = (i % COLS) * W, (i // COLS) * H
    return [[im.getpixel((cx + x, cy + y))[3] > 0 for x in range(W)] for y in range(H)]


def write(im, i, g):
    cx, cy = (i % COLS) * W, (i // COLS) * H
    for y in range(H):
        for x in range(W):
            im.putpixel((cx + x, cy + y), (255, 255, 255, 255) if g[y][x] else (0, 0, 0, 0))


def free(g, y, x):
    return 0 <= y < H and 0 <= x < 5 and not g[y][x]


def capital_terminals(g):
    """The arm of a capital turned at its tip.

    A top arm that runs to the right edge drops a pixel at its end; a
    bottom arm that runs there lifts one. Only where both the pixel and
    the one beyond it are clear -- so a bowl (`B`, `D`) or a diagonal
    (`Z`'s own stroke) is never thickened.
    """
    top, bottom = g[0], g[6]
    if all(top[x] for x in range(1, 5)):
        if free(g, 1, 4) and free(g, 2, 4):
            g[1][4] = True
        # A bar over a central stem (T, Т) turns down at both ends.
        if top[0] and free(g, 1, 0) and free(g, 2, 0):
            g[1][0] = True
    if all(bottom[x] for x in range(1, 5)) and free(g, 5, 4) and free(g, 4, 4):
        g[5][4] = True


def slab_foot(g):
    """A central stem (`T`, `Т`) stands on a slab at its foot.

    **The only stem serif left, and the reason is a review.** The first
    cut also put feet and heads on the edge stems -- `H` on two feet,
    `N` with a heavy corner -- and at button size `Н` read as `И`, `N`
    as a broken `И`, and `Ы` closed up into a blob. A serif on a stem at
    the edge of a five-pixel letter lands in the counter, and the counter
    is what tells `Н` from `И`. A centre stem has air on both sides, so a
    slab under it touches nothing. `the_book_hand_keeps_confusable_letters_apart`
    holds every pair the review named.
    """
    if g[6][2] and g[5][2] and g[4][2] and all(free(g, r, x) for r in (5, 6) for x in (1, 3)) \
            and free(g, 6, 0) and free(g, 6, 4):
        g[6][1] = g[6][3] = True


def ascender_flag(g):
    """A small letter's ascender, flagged at the top on its left: the
    pen's entry stroke. Only a lone stem pixel on the top row, with clear
    air to its left and below that."""
    lit = [x for x in range(5) if g[0][x]]
    if len(lit) == 1:
        x = lit[0]
        if x >= 1 and free(g, 0, x - 1) and free(g, 1, x - 1) and g[1][x]:
            g[0][x - 1] = True


def descender_foot(g):
    """A straight descender ends in a foot, turned in towards the letter's
    middle (`p` to the right, `q` to the left)."""
    lit = [x for x in range(5) if g[8][x]]
    if len(lit) == 1 and g[7][lit[0]]:
        x = lit[0]
        step = 1 if x < 2 else -1
        if free(g, 8, x + step) and free(g, 7, x + step):
            g[8][x + step] = True


def pen_corner(g):
    """The top-left corner of a capital, taken off where a bar meets a
    stem: the corner a pen goes *round* rather than stops at.

    **The second pass, for "handwritten and old".** A square corner is a
    stamp; a pen that comes down the stem and out along the bar leaves a
    turn. One pixel, at one corner, and only where the bar and the stem
    both carry on from it -- so the stem still reaches the cap line through
    the bar and the letter is still the letter: `Е` is not `С`, because its
    stem is whole under the turn.
    """
    # Not on a letter with a stem down the right as well (`П`, `B`, `D`):
    # rounded on one shoulder only, `П` came a pixel nearer `Л` than the
    # review allows (`the_book_hand_keeps_confusable_letters_apart`).
    if g[0][0] and g[0][1] and g[0][2] and g[1][0] and g[2][0] and not g[1][1] and not g[1][4]:
        g[0][0] = False


def exit_flick(g):
    """A small letter's lone stem standing on the baseline leaves it with a
    flick to the right -- the pen lifting off (`l`, `i`, `ł`).

    Only a stem in the middle of the cell, with air on both sides of its
    foot: a stem at the left edge is `h`'s and `n`'s, and a foot there is
    what turned "the" into "tbe" (`the_book_hand_does_not_make_a_small_letter_into_another`).
    """
    lit = [x for x in range(5) if g[6][x]]
    if len(lit) == 1 and 1 <= lit[0] <= 2:
        x = lit[0]
        if g[5][x] and g[4][x] and free(g, 6, x + 1) and free(g, 5, x + 1) and free(g, 6, x - 1)                 and free(g, 5, x - 1) and free(g, 7, x) and free(g, 7, x + 1):
            g[6][x + 1] = True


def restyle(im):
    for i, ch in enumerate(ORDER):
        if not ch.isalpha():
            continue
        g = read(im, i)
        if ch.isupper():
            capital_terminals(g)
            slab_foot(g)
            pen_corner(g)
        else:
            ascender_flag(g)
            descender_foot(g)
            exit_flick(g)
        assert not any(g[y][5] for y in range(H)), f"{ch} has ink in the gap column"
        write(im, i, g)


def specimen(im, path, scale=4):
    lines = [
        "PRIMITIVE  The Stone Age to the Iron Age",
        "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG",
        "the quick brown fox jumps over the lazy dog 0123456789",
        "СЪЕШЬ ЖЕ ЕЩЁ ЭТИХ МЯГКИХ ФРАНЦУЗСКИХ БУЛОК",
        "съешь же ещё этих мягких французских булок, да выпей чаю",
        "ZAŻÓŁĆ GĘŚLĄ JAŹŃ  zażółć gęślą jaźń",
        "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ —–№«»…°",
        "Одиночная игра   По сети   Настройки   Выход",
    ]
    index = {ch: i for i, ch in enumerate(ORDER)}
    width = max(len(s) for s in lines) * W + 8
    out = Image.new("RGBA", (width, len(lines) * (H + 3) + 6), (40, 32, 26, 255))
    for row, text in enumerate(lines):
        for col, ch in enumerate(text):
            if ch == " " or ch not in index:
                continue
            g = read(im, index[ch])
            for y in range(H):
                for x in range(W):
                    if g[y][x]:
                        out.putpixel((4 + col * W + x, 4 + row * (H + 3) + y), (246, 232, 196, 255))
    out = out.resize((out.width * scale, out.height * scale), Image.NEAREST)
    out.save(path)


if __name__ == "__main__":
    im = Image.open(SHEET).convert("RGBA")
    if "--specimen" in sys.argv:
        specimen(im, sys.argv[sys.argv.index("--specimen") + 1])
    else:
        restyle(im)
        im.save(SHEET)
        print("restyled", SHEET)
