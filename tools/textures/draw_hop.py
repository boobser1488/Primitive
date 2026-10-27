#!/usr/bin/env python3
"""Draws wild hop: assets/textures/plants/hop_bine.png, the picture every
cell of a bine wears, and plants/hop_tip.png, the last cell's.

Written for "текстура лианы выглядит слишком мелко": a strand wore the old
sixteen-wide picture four times down a cell a quarter of a block across, a
texel to a sixty-fourth of a block -- leaves the size of a fingernail beside
a world drawn a texel to a sixteenth.

**The picture is laid out for the strand that wears it**
(`plant_spot::bine_strands`, `plant_model::vine`):

* **Everything is in columns 4..11**, eight texels: a strand is half a block
  across and wears exactly those columns, once down its cell, so a texel is
  a sixteenth both ways. Columns 0..3 and 12..15 are empty, and an icon of
  the picture is a narrow bine, which is what one is.
* **The stem leaves the bottom row in the column it enters the top**
  (column 6), so a bine is one stem from the bough down through every cell
  floor; and the tip's top rows are the bine's, so the last cell carries on
  from the one over it.
* **Recoloured, not invented**: the leaf (five by five, three lobes and a
  stalk) and the cone (three by four) are the old picture's own, in its own
  six colours, rearranged to fit -- a leaf either side of a stem that twines
  from one side of the band to the other, and a cone; the tip ends in a cone
  hanging off the last of the stem.

Run from anywhere; deterministic.
"""

import os

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "assets", "textures", "plants")

# The old picture's six colours (plants/hop_bine.png before this script).
PALETTE = {
    "s": (70, 104, 40),  # stem
    "d": (48, 92, 34),  # leaf stalk, the darkest
    "m": (66, 120, 46),  # leaf
    "l": (92, 146, 60),  # leaf, lit
    "c": (150, 160, 86),  # cone
    "C": (186, 196, 112),  # cone, lit
}

# Columns 4..11 of the picture, top row first. `.` is air.
BINE = [
    "..s.....",
    "..s..m..",
    "..s.mlm.",
    "..smlmml",
    "..slmmlm",
    "...sd.d.",
    "....s...",
    "..m..s..",
    ".mlm.s..",
    "mlmmls..",
    "lmmlms..",
    ".d.d.s..",
    "....s.C.",
    "...s.CcC",
    "..s..cCc",
    "..s...c.",
]

TIP = [
    "..s.....",
    "..s..m..",
    "..s.mlm.",
    "..smlmml",
    "..slmmlm",
    "...sd.d.",
    "...s....",
    "...s....",
    "....s...",
    "....s...",
    "....s...",
    "....C...",
    "...CcC..",
    "...cCc..",
    "....c...",
    "........",
]

FIRST_COLUMN = 4


def draw(rows, name):
    assert len(rows) == 16 and all(len(r) == 8 for r in rows), name
    im = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        for x, key in enumerate(row):
            if key != ".":
                im.putpixel((FIRST_COLUMN + x, y), PALETTE[key] + (255,))
    im.save(os.path.join(OUT, name))


# The stem must run on from the bottom row into the top.
assert BINE[-1].index("s") == BINE[0].index("s") == TIP[0].index("s")
draw(BINE, "hop_bine.png")
draw(TIP, "hop_tip.png")
