"""Draws the game's font: a typewriter face on a sixteen-by-sixteen cell.

    python tools/textures/draw_font.py                    # writes assets/fonts/primitive.png
    python tools/textures/draw_font.py --specimen DIR     # specimen sheets, big and at play size
    python tools/textures/draw_font.py --metrics          # prints the numbers engine/font.rs holds

**Why a new face, and why this one.** The owner disliked the six-by-nine
book-hand and asked for letters drawn on sixteen by sixteen, "like a
block", after a reference sheet: a typewriter's slab-serif, one-pixel
strokes, horizontal feet on every stem, a two-storey `a` and `g`, every
letter in the same width. Six by nine cannot carry a slab: a capital
there is five pixels wide, a serif on an edge stem lands in the counter,
and that is why the old face had to give its serifs up (`Н` read as `И`).
Nine pixels wide has room for a three-pixel foot on both stems and a
five-pixel counter between them, so the serifs come back -- on every
stem, which is what makes it a typewriter's letter rather than a printed
one.

**Why rules and a picture and not a table.** The letters are written out
below as pictures, one string a row, because a picture is what the eye
checks and the faults this font has had were all invisible as numbers
(see "Why the font is a file" in `engine/font.rs`). What is a *rule* is
everything a person should not draw twice: a Cyrillic letter that is a
Latin letter is that letter (`А` is `A`, `р` is `p`), an accented letter
is its base with the mark put above, an ogonek is hung under the foot, a
stroke is laid through a stem -- so `Ą` cannot drift a column away from
`A`, which is what the old sheet's `Ą` did. Every rule the Rust tests
hold the sheet to is asserted here first, so a bad drawing fails at
`python`, not at `cargo test`.

## The cell

```
  rows  0..1    marks over a capital (Ё Й Ć Ń Ó Ś Ź Ż)
  rows  2..12   a capital: eleven rows, standing on row 12 (the baseline)
  rows  5..12   a small letter's x-height: eight rows
  rows  2..3    marks over a small letter (row 4 is left clear under them)
  rows 13..15   descenders
  cols  0..8    ink: nine columns, so a centre stem (T I Ж Ш m) has a middle
  col   9       the gap to the next letter (the advance is ten)
  cols 10..15   empty: the cell is square, the letter is not
```

**Why the advance is ten and not sixteen.** A typewriter letter is about
six tenths of an em wide, and the cap height here is eleven: ten is that
proportion, and it is also, multiplied by the new font pixel, *the same
width on the screen as the old six-pixel advance* -- so every line of
text in the game takes exactly the room it took before, and no layout
has to be told the font changed (see `widgets::PIXEL`).

Rejected: a proportional face. Every measurement in the interface rests
on one advance ("Proportional widths" in `engine/font.rs`), and a
typewriter's letters are all one width anyway -- which is what the
reference is.

Rejected: a second, ornamental face for titles. The hand that was drawn
for them (`draw_display_font.py`, removed) existed because six by nine
could not carry an ornament; this cell can, and a title drawn in the
same letters at a bigger size reads as the same game. One face, two
sizes, is how a typewritten page does it.
"""
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent.parent
SHEET = ROOT / "assets" / "fonts" / "primitive.png"

# Must match `font::ORDER`, cell for cell.
ORDER = (" !\"#$%&'()*+,-./0123456789:;<=>?@"
         "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`"
         "abcdefghijklmnopqrstuvwxyz{|}~"
         "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгдежзийклмнопрстуфхцчшщъыьэюяёĄąĆćĘęŁłŃńÓóŚśŹźŻż"
         "—–№«»…°")

CELL = 16          # the square a glyph is drawn in (`font::CELL`)
ADVANCE = 10       # columns from one letter to the next (`font::GLYPH_WIDTH`)
INK = 9            # columns a letter may put ink in
ABOVE = 2          # rows over the cap line (`font::ABOVE`)
CAP = 11           # `font::CAP_HEIGHT`
X_TOP = 5          # first row of the x-height
BASE = ABOVE + CAP - 1   # 12: the row a letter stands on
DESCENT = CELL - BASE - 1  # 3
COLUMNS = 16       # cells across the sheet (`font::SHEET_COLUMNS`)

# ---- the letters, as pictures ----
#
# Each entry is (first row, picture). A capital starts at the cap line
# (row 2) and a small letter without an ascender at the x-height (row 5);
# a picture runs as far down as it needs, so a descender is just more
# rows. Nine characters a row, `#` ink and `.` air.

def art(top, text):
    rows = text.split()
    assert all(len(r) == INK for r in rows), f"a row is not {INK} wide: {rows}"
    return top, rows


C = lambda text: art(ABOVE, text)    # from the cap line
X = lambda text: art(X_TOP, text)    # from the x-height

DRAWN = {
    # ---- capitals ----
    "A": C("""
        ....#.... ....#.... ...#.#... ...#.#... ..#...#.. ..#...#..
        ..#####.. .#.....#. .#.....#. .#.....#. ###...###"""),
    "B": C("""
        #######.. .#.....#. .#.....#. .#.....#. .#....#.. .#####...
        .#....#.. .#.....#. .#.....#. .#.....#. #######.."""),
    "C": C("""
        ..####.#. .#....##. #......#. #........ #........ #........
        #........ #........ #......#. .#....#.. ..####..."""),
    "D": C("""
        ######... .#....#.. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .#....#.. ######..."""),
    "E": C("""
        ########. .#.....#. .#....... .#....... .#...#... .#####...
        .#...#... .#....... .#....... .#.....#. ########."""),
    "F": C("""
        ########. .#.....#. .#....... .#....... .#...#... .#####...
        .#...#... .#....... .#....... .#....... ###......"""),
    "G": C("""
        ..####... .#....#.. #......#. #........ #........ #...####.
        #......#. #......#. #......#. .#....##. ..####.#."""),
    "H": C("""
        ###...### .#.....#. .#.....#. .#.....#. .#.....#. .#######.
        .#.....#. .#.....#. .#.....#. .#.....#. ###...###"""),
    "I": C("""
        .#######. ....#.... ....#.... ....#.... ....#.... ....#....
        ....#.... ....#.... ....#.... ....#.... .#######."""),
    "J": C("""
        ...#####. ......#.. ......#.. ......#.. ......#.. ......#..
        ......#.. ......#.. #.....#.. .#...#... ..###...."""),
    "K": C("""
        ###..###. .#....#.. .#...#... .#..#.... .#.#..... .##......
        .#.#..... .#..#.... .#...#... .#....#.. ###...###"""),
    "L": C("""
        ###...... .#....... .#....... .#....... .#....... .#.......
        .#....... .#....... .#....... .#.....#. ########."""),
    "M": C("""
        ##.....## .##...##. .#.#.#.#. .#..#..#. .#.....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. ###...###"""),
    "N": C("""
        ##....### .##....#. .#.#...#. .#.#...#. .#..#..#. .#..#..#.
        .#...#.#. .#...#.#. .#....##. .#....##. ###....#."""),
    "O": C("""
        ...###... .##...##. #.......# #.......# #.......# #.......#
        #.......# #.......# #.......# .##...##. ...###..."""),
    "P": C("""
        #######.. .#.....#. .#.....#. .#.....#. .#.....#. .######..
        .#....... .#....... .#....... .#....... ###......"""),
    "Q": C("""
        ...###... .##...##. #.......# #.......# #.......# #.......#
        #...#...# #....#..# #.....#.# .##....#. ...####.#"""),
    "R": C("""
        #######.. .#.....#. .#.....#. .#.....#. .#....#.. .#####...
        .#...#... .#....#.. .#....#.. .#.....#. ###....##"""),
    "S": C("""
        ..####.#. .#....##. #......#. #........ .#....... ..#####..
        .......#. ........# #.......# ##.....#. #.#####.."""),
    "T": C("""
        ######### #...#...# ....#.... ....#.... ....#.... ....#....
        ....#.... ....#.... ....#.... ....#.... ..#####.."""),
    "U": C("""
        ###...### .#.....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. ..#####.."""),
    "V": C("""
        ###...### .#.....#. .#.....#. .#.....#. ..#...#.. ..#...#..
        ..#...#.. ...#.#... ...#.#... ....#.... ....#...."""),
    "W": C("""
        ###...### .#.....#. .#.....#. .#.....#. .#..#..#. .#..#..#.
        .#.#.#.#. .#.#.#.#. ..#...#.. ..#...#.. ..#...#.."""),
    "X": C("""
        ###...### .#.....#. ..#...#.. ...#.#... ...#.#... ....#....
        ...#.#... ...#.#... ..#...#.. .#.....#. ###...###"""),
    "Y": C("""
        ###...### .#.....#. ..#...#.. ...#.#... ....#.... ....#....
        ....#.... ....#.... ....#.... ....#.... ..#####.."""),
    "Z": C("""
        ######### #......#. ......#.. .....#... .....#... ....#....
        ...#..... ...#..... ..#...... .#......# #########"""),

    # ---- small letters ----
    "a": X("""
        ..####... .#....#.. ......#.. ..#####.. .#....#.. .#....#..
        .#...##.. ..###.##."""),
    "b": C("""
        ##....... .#....... .#....... .#.####.. .##....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .##....#. .#.####.."""),
    "c": X("""
        ..#####.. .#.....#. .#....... .#....... .#....... .#.......
        .#.....#. ..#####.."""),
    "d": C("""
        ......##. .......#. .......#. ..####.#. .#....##. .#.....#.
        .#.....#. .#.....#. .#.....#. .#....##. ..####.##"""),
    "e": X("""
        ..#####.. .#.....#. .#.....#. .#######. .#....... .#.......
        .#.....#. ..#####.."""),
    "f": C("""
        ....###.. ...#...#. ...#..... .#####... ...#..... ...#.....
        ...#..... ...#..... ...#..... ...#..... .#####..."""),
    "g": X("""
        ..###..## .#...##.. .#...#... .#...#... .#...#... ..###....
        .#....... ..######. .#......# .#......# ..######."""),
    "h": C("""
        ##....... .#....... .#....... .#.####.. .##....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. ###...###"""),
    "i": art(3, """
        ....#.... ......... ...##.... ....#.... ....#.... ....#....
        ....#.... ....#.... ....#.... ..#####.."""),
    "j": art(3, """
        ......#.. ......... .....##.. ......#.. ......#.. ......#..
        ......#.. ......#.. ......#.. ......#.. ......#.. .#...#...
        ..###...."""),
    "k": C("""
        ##....... .#....... .#....... .#...###. .#....#.. .#...#...
        .#..#.... .#.##.... .##..#... .#....#.. ###...###"""),
    "l": C("""
        ..###.... ....#.... ....#.... ....#.... ....#.... ....#....
        ....#.... ....#.... ....#.... ....#.... ..#####.."""),
    "m": X("""
        ####.##.. .#..#..#. .#..#..#. .#..#..#. .#..#..#. .#..#..#.
        .#..#..#. ###.#.###"""),
    "n": X("""
        ##.####.. .##....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. ###...###"""),
    "o": X("""
        ..#####.. .#.....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. ..#####.."""),
    "p": X("""
        ##.####.. .##....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .##....#. .#.####.. .#....... .#....... ###......"""),
    "q": X("""
        ..####.## .#....##. .#.....#. .#.....#. .#.....#. .#.....#.
        .#....##. ..####.#. .......#. .......#. ......###"""),
    "r": X("""
        ##..###.. .#.#...#. .##...... .#....... .#....... .#.......
        .#....... ####....."""),
    "s": X("""
        ..#####.. .#.....#. .#....... ..###.... .....##.. .......#.
        .#.....#. ..#####.."""),
    "t": C("""
        ......... ...#..... ...#..... #######.. ...#..... ...#.....
        ...#..... ...#..... ...#..... ...#...#. ....###.."""),
    "u": X("""
        ##....##. .#.....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#....##. ..####.##"""),
    "v": X("""
        ###...### .#.....#. .#.....#. ..#...#.. ..#...#.. ...#.#...
        ...#.#... ....#...."""),
    "w": X("""
        ###...### .#.....#. .#..#..#. .#..#..#. .#.#.#.#. .#.#.#.#.
        ..#...#.. ..#...#.."""),
    "x": X("""
        ###...### .#.....#. ..#...#.. ...#.#... ....#.... ...#.#...
        ..#...#.. ###...###"""),
    "y": X("""
        ###...### .#.....#. .#.....#. ..#...#.. ..#...#.. ...#.#...
        ...#.#... ....#.... ...#..... ..#...... ###......"""),
    "z": X("""
        ########. .#....#.. .....#... ....#.... ...#..... ..#......
        .#....#.. ########."""),

    # ---- digits: seven wide, so a column of figures reads as figures ----
    "0": C("""
        ..#####.. .#.....#. .#.....#. .#....##. .#...#.#. .#..#..#.
        .#.#...#. .##....#. .#.....#. .#.....#. ..#####.."""),
    "1": C("""
        ....#.... ...##.... ..#.#.... ....#.... ....#.... ....#....
        ....#.... ....#.... ....#.... ....#.... ..#####.."""),
    "2": C("""
        ..#####.. .#.....#. .#.....#. .......#. ......#.. .....#...
        ....#.... ...#..... ..#...... .#.....#. .#######."""),
    "3": C("""
        .#######. ......#.. .....#... ....#.... ...####.. .......#.
        .......#. .......#. .#.....#. .#....#.. ..####..."""),
    "4": C("""
        .....##.. ....#.#.. ....#.#.. ...#..#.. ...#..#.. ..#...#..
        .#....#.. ########. ......#.. ......#.. ....####."""),
    "5": C("""
        .#######. .#....... .#....... .#....... .#####... ......#..
        .......#. .......#. .#.....#. .#....#.. ..####..."""),
    "6": C("""
        ....###.. ...#..... ..#...... .#....... .#.####.. .##....#.
        .#.....#. .#.....#. .#.....#. .#.....#. ..#####.."""),
    "7": C("""
        .#######. .#.....#. .......#. ......#.. ......#.. .....#...
        .....#... ....#.... ....#.... ....#.... ....#...."""),
    "8": C("""
        ..#####.. .#.....#. .#.....#. .#.....#. ..#...#.. ...###...
        ..#...#.. .#.....#. .#.....#. .#.....#. ..#####.."""),
    "9": C("""
        ..#####.. .#.....#. .#.....#. .#.....#. .#.....#. .#....##.
        ..####.#. .......#. ......#.. .....#... ..###...."""),

    # ---- Cyrillic capitals that are not Latin ones ----
    "Б": C("""
        ########. .#.....#. .#....... .#....... .######.. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. #######.."""),
    "Г": C("""
        ########. .#.....#. .#....... .#....... .#....... .#.......
        .#....... .#....... .#....... .#....... ###......"""),
    "Д": C("""
        ..######. ...#..#.. ...#..#.. ...#..#.. ..#...#.. ..#...#..
        ..#...#.. .#....#.. .#....#.. .#....#.. ######### #.......#
        #.......#"""),
    "Ж": C("""
        #...#...# #...#...# .#..#..#. .#..#..#. ..#.#.#.. ...###...
        ..#.#.#.. .#..#..#. .#..#..#. #...#...# #..###..#"""),
    "З": C("""
        ..#####.. .#.....#. .......#. .......#. ......#.. ...###...
        ......#.. .......#. .......#. .#.....#. ..#####.."""),
    "И": C("""
        ###....## .#....##. .#...#.#. .#...#.#. .#..#..#. .#..#..#.
        .#.#...#. .#.#...#. .##....#. .##....#. .#....###"""),
    "Л": C("""
        ..######. ...#...#. ...#...#. ...#...#. ...#...#. ...#...#.
        ..#....#. ..#....#. ..#....#. .#.....#. #.....###"""),
    "П": C("""
        ######### .#.....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. ###...###"""),
    "У": C("""
        ###...### .#.....#. .#.....#. ..#...#.. ..#...#.. ...#.#...
        ...#.#... ....#.... ...#..... ..#...... ##......."""),
    "Ф": C("""
        ..#####.. ....#.... .#######. #...#...# #...#...# #...#...#
        #...#...# .#######. ....#.... ....#.... ..#####.."""),
    "Ц": C("""
        ###..###. .#....#.. .#....#.. .#....#.. .#....#.. .#....#..
        .#....#.. .#....#.. .#....#.. .#....#.. ########. .......#.
        .......#."""),
    "Ч": C("""
        ###...### .#.....#. .#.....#. .#.....#. .#....##. ..####.#.
        .......#. .......#. .......#. .......#. ......###"""),
    "Ш": C("""
        ##.###.## .#..#..#. .#..#..#. .#..#..#. .#..#..#. .#..#..#.
        .#..#..#. .#..#..#. .#..#..#. .#..#..#. #########"""),
    "Щ": C("""
        ##.###.#. .#..#..#. .#..#..#. .#..#..#. .#..#..#. .#..#..#.
        .#..#..#. .#..#..#. .#..#..#. .#..#..#. ######### ........#
        ........#"""),
    "Ъ": C("""
        ###...... #.#...... ..#...... ..#...... ..#####.. ..#....#.
        ..#.....# ..#.....# ..#.....# ..#....#. .######.."""),
    "Ы": C("""
        ###...### .#.....#. .#.....#. .#.....#. .####..#. .#...#.#.
        .#...#.#. .#...#.#. .#...#.#. .#...#.#. #####.###"""),
    "Ь": C("""
        ###...... .#....... .#....... .#....... .######.. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. #######.."""),
    # `C` turned round, with its bar -- not `З` with a straight back,
    # which is what the first drawing was and what read as a `3`.
    "Э": C("""
        .#.####.. .##....#. .#......# ........# ........# ...######
        ........# ........# .#......# ..#....#. ...####.."""),
    # **A stem, a bar, and an `O` two clear columns off.** It was a stem at
    # column 1 and the `O`'s side at column 3, one column of air between
    # them with the bar its only filling: the stem's slab feet ran into the
    # `O`'s corners, the bar was one pixel in a one-pixel gap, and the tab
    # `РЮКЗАК` read `PIOKЗAK` at every size (the night check's
    # `08_ru_tab_rukzak_glyph_zoom.png`). Two columns of air are what the
    # four reads of `hotbar.wgsl` keep apart at a pixel and a third a font
    # pixel, and a two-pixel bar across them is still a bar.
    "Ю": C("""
        ###..###. .#..#...# .#..#...# .#..#...# .#..#...# .####...#
        .#..#...# .#..#...# .#..#...# .#..#...# ###..###."""),
    "Я": C("""
        ..####### .#.....#. .#.....#. .#.....#. ..#....#. ...#####.
        ...#...#. ..#....#. ..#....#. .#.....#. ##....###"""),

    # ---- Cyrillic small letters that are not Latin ones ----
    "б": C("""
        ......##. ...###... ..#...... .#.####.. .##....#. .#.....#.
        .#.....#. .#.....#. .#.....#. .#.....#. ..#####.."""),
    "в": X("""
        ######... .#....#.. .#....#.. .#####... .#.....#. .#.....#.
        .#.....#. #######.."""),
    "г": X("""
        #######.. .#....#.. .#....... .#....... .#....... .#.......
        .#....... ###......"""),
    "д": X("""
        ..#####.. ...#..#.. ...#..#.. ..#...#.. ..#...#.. .#....#..
        .#....#.. ########. #......#. #......#."""),
    "ж": X("""
        #...#...# .#..#..#. ..#.#.#.. ...###... ..#.#.#.. .#..#..#.
        #...#...# #...#...#"""),
    "з": X("""
        ..####... .#....#.. ......#.. ...###... ......#.. .......#.
        .#.....#. ..#####.."""),
    "и": X("""
        ##....##. .#.....#. .#....##. .#...#.#. .#..#..#. .#.#...#.
        .##....#. .#.....##"""),
    "к": X("""
        ##...###. .#....#.. .#...#... .####.... .#...#... .#....#..
        .#....#.. ##.....##"""),
    "л": X("""
        ..######. ..#....#. ..#....#. ..#....#. ..#....#. ..#....#.
        .#.....#. #.....###"""),
    "м": X("""
        ##.....## .##...##. .#.#.#.#. .#..#..#. .#.....#. .#.....#.
        .#.....#. ###...###"""),
    "н": X("""
        ###...### .#.....#. .#.....#. .#######. .#.....#. .#.....#.
        .#.....#. ###...###"""),
    "п": X("""
        ######### .#.....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. ###...###"""),
    "т": X("""
        ######### #...#...# ....#.... ....#.... ....#.... ....#....
        ....#.... ..#####.."""),
    "ф": C("""
        ....#.... ....#.... ....#.... ..#####.. .#..#..#. #...#...#
        #...#...# #...#...# #...#...# .#..#..#. ..#####.. ....#....
        ....#.... ..#####.."""),
    "ц": X("""
        ##....##. .#.....#. .#.....#. .#.....#. .#.....#. .#.....#.
        .#.....#. .######## ........# ........#"""),
    "ч": X("""
        ##....##. .#.....#. .#.....#. .#....##. ..####.#. .......#.
        .......#. ......###"""),
    "ш": X("""
        ##.##.##. .#..#..#. .#..#..#. .#..#..#. .#..#..#. .#..#..#.
        .#..#..#. .#######."""),
    "щ": X("""
        ##.##.##. .#..#..#. .#..#..#. .#..#..#. .#..#..#. .#..#..#.
        .#..#..#. .######## ........# ........#"""),
    "ъ": X("""
        ###...... ..#...... ..#...... ..#####.. ..#....#. ..#....#.
        ..#....#. .######.."""),
    "ы": X("""
        ##.....## .#.....#. .#.....#. .####..#. .#...#.#. .#...#.#.
        .#...#.#. #####.###"""),
    "ь": X("""
        ##....... .#....... .#....... .#####... .#....#.. .#....#..
        .#....#.. ######..."""),
    "э": X("""
        ..#####.. .#.....#. .......#. ...#####. .......#. .......#.
        .#.....#. ..#####.."""),
    # The small one for the capital's reason: two columns between the stem
    # and the `o`, not one, or `юла` reads `iola`.
    "ю": X("""
        ##...###. .#..#...# .#..#...# .####...# .#..#...# .#..#...#
        .#..#...# ##...###."""),
    "я": X("""
        ..######. .#.....#. .#.....#. ..######. ...#...#. ..#....#.
        .#.....#. ##....###"""),

    # ---- punctuation and signs ----
    "!": C("""
        ....#.... ....#.... ....#.... ....#.... ....#.... ....#....
        ....#.... ......... ......... ....#.... ....#...."""),
    '"': C("""
        ..#...#.. ..#...#.. ..#...#.."""),
    "#": art(3, """
        ..#...#.. ..#...#.. ######### ..#...#.. ..#...#.. ..#...#..
        ######### ..#...#.. ..#...#.."""),
    "$": C("""
        ....#.... ..#####.. .#..#..#. .#..#.... ..#.#.... ...###...
        ....#.#.. ....#..#. .#..#..#. ..#####.. ....#...."""),
    "%": C("""
        .##....#. #..#..#.. #..#..#.. .##..#... .....#... ....#....
        ...#..... ...#..##. ..#..#..# ..#..#..# .#....##."""),
    "&": C("""
        ..###.... .#...#... .#...#... ..#.#.... ..##..... .#..#..#.
        #....#.#. #.....#.. #.....#.. .#...#.#. ..###...#"""),
    "'": C("""
        ....#.... ....#.... ....#...."""),
    "(": C("""
        .....#... ....#.... ...#..... ...#..... ...#..... ...#.....
        ...#..... ...#..... ...#..... ....#.... .....#..."""),
    ")": C("""
        ...#..... ....#.... .....#... .....#... .....#... .....#...
        .....#... .....#... .....#... ....#.... ...#....."""),
    "*": art(3, """
        ....#.... .#..#..#. ..#.#.#.. ...###... ..#.#.#.. .#..#..#.
        ....#...."""),
    "+": art(5, """
        ....#.... ....#.... ....#.... .#######. ....#.... ....#....
        ....#...."""),
    ",": art(11, """
        ...##.... ...##.... ....#.... ...#....."""),
    "-": art(8, """
        ..#####.."""),
    ".": art(11, """
        ...##.... ...##...."""),
    "/": C("""
        .......#. .......#. ......#.. ......#.. .....#... ....#....
        ...#..... ..#...... ..#...... .#....... .#......."""),
    ":": art(6, """
        ...##.... ...##.... ......... ......... ......... ...##....
        ...##...."""),
    ";": art(6, """
        ...##.... ...##.... ......... ......... ......... ...##....
        ...##.... ....#.... ...#....."""),
    "<": art(4, """
        .......#. .....##.. ...##.... .##...... #........ .##......
        ...##.... .....##.. .......#."""),
    "=": art(6, """
        .#######. ......... ......... ......... .#######."""),
    ">": art(4, """
        .#....... ..##..... ....##... ......##. ........# ......##.
        ....##... ..##..... .#......."""),
    "?": C("""
        ..#####.. .#.....#. .#.....#. .......#. ......#.. .....#...
        ....#.... ....#.... ......... ....#.... ....#...."""),
    "@": C("""
        ..#####.. .#.....#. #.......# #..####.# #.#...#.# #.#...#.#
        #.#..##.# #..##.##. #........ .#....... ..######."""),
    "[": C("""
        ..####... ..#...... ..#...... ..#...... ..#...... ..#......
        ..#...... ..#...... ..#...... ..#...... ..####..."""),
    "\\": C("""
        .#....... .#....... ..#...... ..#...... ...#..... ....#....
        .....#... ......#.. ......#.. .......#. .......#."""),
    "]": C("""
        ...####.. ......#.. ......#.. ......#.. ......#.. ......#..
        ......#.. ......#.. ......#.. ......#.. ...####.."""),
    "^": C("""
        ....#.... ...#.#... ..#...#.. .#.....#."""),
    "`": C("""
        ...#..... ....#...."""),
    "{": C("""
        .....##.. ....#.... ....#.... ....#.... ....#.... ..##.....
        ....#.... ....#.... ....#.... ....#.... .....##.."""),
    "|": C("""
        ....#.... ....#.... ....#.... ....#.... ....#.... ....#....
        ....#.... ....#.... ....#.... ....#.... ....#...."""),
    "}": C("""
        ..##..... ....#.... ....#.... ....#.... ....#.... ......##.
        ....#.... ....#.... ....#.... ....#.... ..##....."""),
    "~": art(7, """
        ..##....# .#..#..#. #....##.."""),
    "—": art(8, """
        #########"""),
    "–": art(8, """
        ..#####.."""),
    "№": C("""
        #...#.... ##..#.... ##..#.... #.#.#..#. #.#.#.#.# #..##.#.#
        #..##..#. #...#.... #...#.### #...#.... #...#...."""),
    "«": art(6, """
        ...#...#. ..#...#.. .#...#... ..#...#.. ...#...#."""),
    "»": art(6, """
        .#...#... ..#...#.. ...#...#. ..#...#.. .#...#..."""),
    "…": art(11, """
        #...#...# #...#...#"""),
    "°": C("""
        ...###... ..#...#.. ..#...#.. ...###..."""),
}

# ---- the rules ----

# A Cyrillic letter that is a Latin letter is that letter, pixel for
# pixel: a Russian word set beside an English one must not have two As.
SAME = {
    "А": "A", "В": "B", "Е": "E", "К": "K", "М": "M", "Н": "H", "О": "O",
    "Р": "P", "С": "C", "Т": "T", "Х": "X",
    "а": "a", "е": "e", "о": "o", "р": "p", "с": "c", "у": "y", "х": "x",
}

# Marks, as (row, column) pixels. Over a capital they live in rows 0..1;
# over a small letter in rows 2..3, with row 4 clear under them. Each is
# placed where it touches nothing of the letter but a corner -- which is
# why the acute over `Ó Ć Ś` leans right of centre (their tops are wide)
# and the ones over `Ź Ż` are a single row (`Z`'s bar is the full width,
# so a second row would sit on it).
ACUTE_CAP = [(1, 6), (0, 7)]
MARKED = {
    "Ё": ("E", [(0, 2), (0, 6)]),
    "Й": ("И", [(0, 2), (0, 6), (1, 3), (1, 4), (1, 5)]),
    "Ć": ("C", ACUTE_CAP),
    "Ó": ("O", ACUTE_CAP),
    "Ś": ("S", ACUTE_CAP),
    "Ń": ("N", [(1, 4), (0, 5)]),
    "Ź": ("Z", [(0, 4), (0, 5)]),
    "Ż": ("Z", [(0, 4)]),
    "ё": ("е", [(3, 2), (3, 6)]),
    "й": ("и", [(2, 2), (2, 6), (3, 3), (3, 4), (3, 5)]),
    "ć": ("c", [(3, 4), (2, 5)]),
    "ń": ("n", [(3, 4), (2, 5)]),
    "ó": ("o", [(3, 4), (2, 5)]),
    "ś": ("s", [(3, 4), (2, 5)]),
    "ź": ("z", [(3, 4), (2, 5)]),
    "ż": ("z", [(3, 4)]),
}

# An ogonek hangs from the right foot and curls back out, in the
# descender rows -- so `Ą` is `A` down to the baseline, exactly.
OGONEK = {
    "Ą": ("A", [(13, 7), (14, 6), (15, 7), (15, 8)]),
    "ą": ("a", [(13, 7), (14, 6), (15, 7), (15, 8)]),
    "Ę": ("E", [(13, 6), (14, 5), (15, 6), (15, 7)]),
    "ę": ("e", [(13, 5), (14, 4), (15, 5), (15, 6)]),
}

# A stroke laid through a stem, rising to the right.
STROKED = {
    "Ł": ("L", [(9, 0), (7, 2), (6, 3)]),
    "ł": ("l", [(9, 2), (8, 3), (6, 5), (5, 6)]),
}

# The characters that hang below the baseline. A decision, not a
# measurement: `engine/font.rs` holds the same list.
DESCENDING = set(",;_gjpqyДЦЩдрудфцщĄąĘę")


def blank():
    return [[False] * CELL for _ in range(CELL)]


def place(g, top, rows):
    for dy, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch == "#":
                g[top + dy][x] = True


def build():
    glyphs = {}

    def get(c):
        if c in glyphs:
            return glyphs[c]
        g = blank()
        if c == " ":
            pass
        elif c == "_":
            # The deliberate exception to the gap column: an underscore
            # spans the whole advance, so a run of them is one rule.
            for x in range(ADVANCE):
                g[14][x] = True
        elif c in DRAWN:
            place(g, *DRAWN[c])
        elif c in SAME:
            g = [r[:] for r in get(SAME[c])]
        elif c in MARKED or c in OGONEK or c in STROKED:
            base, marks = (MARKED.get(c) or OGONEK.get(c) or STROKED.get(c))
            g = [r[:] for r in get(base)]
            for y, x in marks:
                g[y][x] = True
        else:
            raise SystemExit(f"{c!r} has no drawing and no rule")
        glyphs[c] = g
        return g

    for c in ORDER:
        get(c)
    check(glyphs)
    return glyphs


def check(glyphs):
    """What `engine/font.rs` tests, asked first."""
    for c, g in glyphs.items():
        if c != "_":
            assert not any(g[y][x] for y in range(CELL) for x in range(INK, CELL)), \
                f"{c!r} has ink in the gap or past it"
        descends = any(g[y][x] for y in range(BASE + 1, CELL) for x in range(CELL))
        assert descends == (c in DESCENDING), f"{c!r} descends: {descends}"
        if c.isalpha() and c.isupper():
            assert any(g[ABOVE]), f"{c!r} does not reach the cap line"
            assert any(g[BASE]), f"{c!r} does not stand on the baseline"
            assert not any(any(g[y]) for y in range(ABOVE)) or c in MARKED, \
                f"{c!r} puts ink over the cap line without a mark"
        if c.isalpha() and c.islower():
            assert any(g[BASE]), f"{c!r} floats above the baseline"
        if c not in " " and c != "_":
            assert any(any(r) for r in g), f"{c!r} is blank"
    # Marks stay off the letter: nothing of a mark shares an edge with
    # the letter under it, only (where the room ran out) a corner.
    for c, (base, marks) in MARKED.items():
        b = glyphs[base]
        for y, x in marks:
            for dy, dx in ((1, 0), (0, 1), (0, -1)):
                yy, xx = y + dy, x + dx
                if 0 <= yy < CELL and 0 <= xx < CELL and (yy, xx) not in marks:
                    assert not b[yy][xx], f"{c!r}'s mark sits on {base!r} at {(y, x)}"


def apart(glyphs, a, b):
    return sum(glyphs[a][y][x] != glyphs[b][y][x] for y in range(CELL) for x in range(CELL))


CONFUSABLE = [("Н", "И"), ("N", "И"), ("H", "N"), ("Ы", "Ь"), ("П", "Л"), ("Ш", "Щ"),
              ("O", "Q"), ("O", "0"), ("l", "I"), ("I", "1"), ("l", "1"), ("h", "b"),
              ("n", "h"), ("E", "F"), ("T", "Г"), ("Е", "Ё"), ("и", "н"), ("ь", "ы"),
              ("З", "Э"), ("З", "3"), ("6", "б"), ("c", "e"), ("n", "п"), ("u", "и")]


def sheet(glyphs):
    rows = -(-len(ORDER) // COLUMNS)
    im = Image.new("RGBA", (COLUMNS * CELL, rows * CELL), (0, 0, 0, 0))
    for i, c in enumerate(ORDER):
        ox, oy = (i % COLUMNS) * CELL, (i // COLUMNS) * CELL
        g = glyphs[c]
        for y in range(CELL):
            for x in range(CELL):
                if g[y][x]:
                    im.putpixel((ox + x, oy + y), (255, 255, 255, 255))
    return im


# ---- specimens ----

LINES = [
    "PRIMITIVE  The Stone Age to the Iron Age",
    "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG",
    "the quick brown fox jumps over the lazy dog",
    "СЪЕШЬ ЖЕ ЕЩЁ ЭТИХ МЯГКИХ ФРАНЦУЗСКИХ БУЛОК",
    "съешь же ещё этих мягких французских булок, да выпей чаю",
    "ZAŻÓŁĆ GĘŚLĄ JAŹŃ   zażółć gęślą jaźń",
    "0123456789  36.6° 128 №7  -12°  3/4  50%",
    "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ —–«»…",
    "НИ НЫ ЫЬ ПЛ ШЩ OQ0 lI1 rn m hb ЗЭ3",
    "Одиночная игра   По сети   Настройки   Выход",
]


def render(rows_of, lines, advance, height, top_pad, pixel, background, ink):
    """Text laid out the way the game lays it out, at `pixel` screen
    pixels to a font pixel, with the 2x2 coverage `hotbar.wgsl` takes --
    so a specimen at play size shows what a phone shows, sub-pixel
    strokes and all."""
    width = max(len(s) for s in lines) * advance + 2 * top_pad
    pitch = height + 4
    w = int(round(width * pixel)) + 8
    h = int(round((len(lines) * pitch + top_pad) * pixel)) + 8
    out = Image.new("RGB", (w, h), background)
    px = out.load()
    for line_no, text in enumerate(lines):
        for col, ch in enumerate(text):
            g = rows_of(ch)
            if g is None:
                continue
            gx0 = 4 + (top_pad + col * advance) * pixel
            gy0 = 4 + (top_pad + line_no * pitch) * pixel
            x_lo, x_hi = int(gx0), int(gx0 + advance * pixel) + 1
            y_lo, y_hi = int(gy0), int(gy0 + height * pixel) + 1
            for sy in range(y_lo, min(y_hi, h)):
                for sx in range(x_lo, min(x_hi, w)):
                    cover = 0
                    for oy in (0.25, 0.75):
                        for ox in (0.25, 0.75):
                            tx = (sx + ox - gx0) / pixel
                            ty = (sy + oy - gy0) / pixel
                            if 0 <= tx < advance and 0 <= ty < height and g[int(ty)][int(tx)]:
                                cover += 1
                    if cover:
                        a = cover / 4
                        old = px[sx, sy]
                        px[sx, sy] = tuple(int(old[k] * (1 - a) + ink[k] * a) for k in range(3))
    return out


def old_face(path):
    """The six-by-nine sheet, for the 'before' of a before-and-after."""
    im = Image.open(path).convert("RGBA")
    index = {c: i for i, c in enumerate(ORDER)}

    def rows(ch):
        if ch not in index or ch == " ":
            return None
        i = index[ch]
        cx, cy = (i % 16) * 6, (i // 16) * 9
        return [[im.getpixel((cx + x, cy + y))[3] > 0 for x in range(6)] for y in range(9)]
    return rows


def specimens(glyphs, out_dir, old_sheet=None):
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    background, ink = (40, 32, 26), (246, 232, 196)
    new_rows = lambda ch: glyphs.get(ch) if ch != " " else None
    # Big: every pixel visible.
    render(new_rows, LINES, ADVANCE, CELL, 2, 3, background, ink).save(out / "font_after_big.png")
    # At play size: the body text at 1080 lines (1.40 screen pixels a
    # font pixel) and the smallest note at 720 (0.81) -- the two ends of
    # what the interface asks of the face.
    for name, pixel in (("1080_body", 1.40), ("720_note", 0.81)):
        render(new_rows, LINES, ADVANCE, CELL, 2, pixel, background, ink).save(out / f"font_after_{name}.png")
    if old_sheet:
        old = old_face(old_sheet)
        render(old, LINES, 6, 9, 1, 5, background, ink).save(out / "font_before_big.png")
        # The same on-screen sizes: an old font pixel was 5/3 of a new one.
        for name, pixel in (("1080_body", 1.40 * 10 / 6), ("720_note", 0.81 * 10 / 6)):
            render(old, LINES, 6, 9, 1, pixel, background, ink).save(out / f"font_before_{name}.png")


def metrics():
    print(f"CELL={CELL} GLYPH_WIDTH(advance)={ADVANCE} ink columns={INK} ABOVE={ABOVE} "
          f"CAP_HEIGHT={CAP} x-height={BASE - X_TOP + 1} DESCENT={DESCENT} "
          f"GLYPH_HEIGHT(cap+descent)={CAP + DESCENT}")


if __name__ == "__main__":
    glyphs = build()
    if "--metrics" in sys.argv:
        metrics()
        for a, b in CONFUSABLE:
            print(f"  {a}/{b}: {apart(glyphs, a, b)} pixels apart")
    elif "--specimen" in sys.argv:
        at = sys.argv.index("--specimen")
        old = sys.argv[at + 2] if len(sys.argv) > at + 2 else None
        specimens(glyphs, sys.argv[at + 1], old)
    else:
        sheet(glyphs).save(SHEET)
        print("wrote", SHEET)
        metrics()
