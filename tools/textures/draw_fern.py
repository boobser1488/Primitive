#!/usr/bin/env python3
"""Draws the fern: assets/textures/plants/fern_frond.png, the one frond a
fern's every frond and a bracken's top wear, and plants/fern.png, the whole
fern as a cross past the near line and as the icon.

Drawn from the owner's photograph -- "переделай папоротник, чтобы он был как
на фото, только не так детально": one frond, a thin pale rachis and narrow
pinnae standing out from it in opposite pairs, longest at the foot and
shorter to the tip, so the whole frond is a long lance.

**The frond picture is laid out for the strip that wears it**
(`plant_model::fern`):

* **The rachis is column 7, one texel**, and the strip's crease runs down
  its middle (`plant_model::RACHIS_U`): each half of the strip wears the
  seven and a half texels on its side. Column 15 is empty, which is what
  keeps the two halves the same width.
* **Up the picture is out along the frond**: the foot is the bottom row.
  The two rows at the foot are the bare stipe, browner -- a bracken's stalk
  is painted with its texel (`plant_model::MIDRIB`).
* **Each pinna is one texel thick with a texel of air between pairs**,
  seven pairs: a pinna two texels thick left room for four, and a fern of
  four pairs read as a ladder. No teeth: "не так детально", and a notch
  one texel deep in a pinna one texel thick is a gap.
* **The pinnae stay inside the outline the strip is cut to**
  (`plant_model::FROND_OUTLINE`, half-widths in texels at the foot, a third,
  two thirds and the tip): the strip is a lance, not a rectangle, so it
  throws no transparent corners outside the plant's aim box. `LENGTHS`
  below is that outline less the rachis, rounded down.

The palette is the meadow's (`plantain.png`, `flower_leaves.png`) pushed a
step toward yellow -- the photograph's fresh green -- and the stipe is
bracken's stalk brown. The climate tint lies over all of it as it does over
every foliage plant.

Run from anywhere; deterministic.
"""

import os

from PIL import Image

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "textures", "plants")

# Chosen through the renderer, not on their own: a foliage picture is drawn
# under the climate tint and the grade, which take a fifth of the green out
# of it -- the first palette, a step yellower than the meadow's on paper,
# came out of `fern_repro` pale khaki against the grass.
#
# **The meadow's own leaf greens, a hair yellower, and no lighter.** The
# second palette (86C244 / 64A234 / 447826, rachis 8CB24A) was chosen to
# come out "a fresh yellow-green a shade lighter than the turf", and a shade
# was not what it came out: `fern_repro::the_fern_among_its_neighbours`
# measured the fern at 181 of luminance in a meadow at noon among plants at
# 99 to 134 -- brighter than every leaf round it, with only a flower's
# petals near it -- and the owner saw it at once ("папоротник выглядит
# светлее других растений"). A fern on a wood's floor is a darker green
# than the grass of the clearing, not a lit one; these sit it inside the
# range of the plantain, the bilberry and the high grass in every light the
# tool measures.
#
# **And then a twelfth lighter** (2026-10-30, "папоротник чуть светлее
# сделай"): the third palette sat the frond at 106.7 of picture luminance,
# in the lower middle of its neighbours (81 to 118.5), and on the owner's
# screen that read as a fern a touch too dull among the meadow's greens.
# Every colour is multiplied by `LIFT`, so the frond's own light and dark
# keep their ratio; `a_ferns_pictures_are_no_lighter_than_the_leaves_it_grows_among`
# still holds it under the lightest leaf round it, which is the line the
# second palette crossed.
LIFT = 1.08


def lifted(colour):
    r, g, b, a = colour
    return (min(255, round(r * LIFT)), min(255, round(g * LIFT)), min(255, round(b * LIFT)), a)


LIGHT = lifted((0x54, 0x84, 0x38, 255))
MID = lifted((0x42, 0x6C, 0x2E, 255))
DARK = lifted((0x32, 0x58, 0x24, 255))
RACHIS = lifted((0x64, 0x84, 0x40, 255))
STIPE = lifted((0x6A, 0x67, 0x39, 255))
CLEAR = (0, 0, 0, 0)

RACHIS_COLUMN = 7
# Pinna rows, foot to tip, and how many texels each pinna reaches out from
# the rachis on either side. See the module note for where the numbers come
# from; a pinna of four or more sweeps its last two texels a row toward the
# tip, and is one shorter for it, because the outline narrows a row up.
LENGTHS = [(13, 7), (11, 6), (9, 5), (7, 4), (5, 3), (3, 2), (2, 1)]


def frond():
    image = Image.new("RGBA", (16, 16), CLEAR)
    put = image.putpixel
    for y in range(16):
        put((RACHIS_COLUMN, y), STIPE if y >= 14 else RACHIS)
    # The tip is the frond's newest, palest growth, a short point of light
    # green over the last pinnae.
    put((RACHIS_COLUMN, 0), LIGHT)
    put((RACHIS_COLUMN, 1), LIGHT)
    for row, length in LENGTHS:
        for side in (-1, 1):
            for k in range(1, length + 1):
                x = RACHIS_COLUMN + side * k
                # **Swept toward the tip, one colour along.** Level pinnae
                # in light and mid by turns -- teeth, the first drawing --
                # came out of the renderer as rungs: a frond read as a
                # ladder from two blocks. A pinna's outer two texels a row
                # up is the curve a frond drawn by hand has, and the
                # outermost texel a shade darker is its point.
                y = row - 1 if length >= 4 and k > length - 2 else row
                colour = DARK if k == length and length > 2 else (LIGHT if k <= (length + 1) // 2 else MID)
                put((x, y), colour)
            # No broad foot where a pinna meets the rachis: a dark texel in
            # the row of air beside the rachis, tried, filled the air there
            # and the rachis came out of the renderer three texels wide.
    return image


def whole_fern():
    """The fern as one picture: three fronds out of a crown at the foot,
    the middle one upright and the two beside it leaning out -- each the
    frond picture's lance in small, the shape the strips draw near, at the
    size the cross is seen far off and the icon is.

    **Pinnae are rows, not stubs square to a leaning rachis.** Stubs turned
    to follow a rachis two columns a step come out at eight directions and a
    clump of three fronds read as a tangle of twigs; level rows of pinnae on
    a leaning rachis read as fronds, the way a hand draws them. The middle
    frond's pinnae are on the even rows and its neighbours' on the odd, so
    no pinna lies on another.
    """
    image = Image.new("RGBA", (16, 16), CLEAR)

    def put(x, y, colour):
        if 0 <= x < 16 and 0 <= y < 16:
            image.putpixel((x, y), colour)

    # The middle frond: rachis, then (row, reach) of its pinnae.
    for y in range(3, 15):
        put(7, y, DARK)
    put(7, 2, LIGHT)
    for row, reach in [(12, 2), (10, 3), (8, 2), (6, 2), (4, 1)]:
        for side in (-1, 1):
            for k in range(1, reach + 1):
                put(7 + side * k, row, LIGHT if k % 2 else MID)
    # The leaning fronds, mirrored: a rachis a column out every two rows,
    # pinnae longer on the outside than toward the middle frond.
    lean = [(5, 13), (5, 12), (4, 11), (4, 10), (3, 9), (3, 8), (2, 7), (2, 6), (1, 5)]
    for mirror in (False, True):
        at = (lambda x: 14 - x) if mirror else (lambda x: x)
        out = 1 if mirror else -1
        put(at(6), 14, DARK)
        for x, y in lean:
            put(at(x), y, DARK)
        put(at(0), 4, LIGHT)
        for (x, y), reach in zip(lean[2::2], [3, 2, 2, 1]):
            for k in range(1, reach + 1):
                put(at(x) + out * k, y, LIGHT if k % 2 else MID)
            put(at(x) - out, y, MID)
    put(7, 15, STIPE)
    return image


if __name__ == "__main__":
    frond().save(os.path.join(ROOT, "fern_frond.png"))
    whole_fern().save(os.path.join(ROOT, "fern.png"))
    print("wrote fern_frond.png and fern.png")
