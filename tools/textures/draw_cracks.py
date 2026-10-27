#!/usr/bin/env python3
"""Draws the ground's two cracked pictures: assets/textures/terrain/
cracked_turf_top.png and cracked_earth.png.

**Torn turf** (`types::BLOCK_CRACKED_TURF`) is the warning a slope gives
before it slides: the sod at the crown split across, the soil showing in
the tear. It is the grass top with one ragged line through it, and the
line is the dirt picture's own dark browns -- so the tear is earth and not
a black scribble, and the climate tint (which the shader weighs by how
green a texel is) leaves the brown where it is and tints the turf round it
exactly as it tints the meadow beside. One tear and a branch, not a web:
a web reads as a texture, a tear reads as something that happened.

**Cracked earth** (`types::BLOCK_CRACKED_EARTH`) is the sign of a drought:
bare earth dried pale and parted into plates. The dirt picture lifted a
step towards dust (every colour moved toward the sandy soil's khaki), with
the plates' edges in the dirt's darkest brown and their rims a step
lighter, which is how a mud crack catches the sun.

**A recolouring, not a new drawing** (the pack's rule): every colour is the
grass's or the dirt's own, or the dirt's moved by one fixed amount.
Deterministic -- the same files every run -- so a diff of the pictures is a
diff of this script.

Run from the repository root:  python tools/textures/draw_cracks.py
"""

import os
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
TERRAIN = os.path.join(HERE, os.pardir, os.pardir, "assets", "textures", "terrain")
N = 16


def load(name):
    return Image.open(os.path.join(TERRAIN, name)).convert("RGBA")


def luma(c):
    return 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]


def dirt_shades():
    """The dirt picture's colours, darkest first."""
    px = load("dirt.png").load()
    seen = {px[x, y] for y in range(N) for x in range(N)}
    return sorted(seen, key=luma)


# The tear across the turf: a ragged line from the west edge to the east,
# and a short branch off it. Written out rather than generated, so the
# picture is a decision and not a seed.
TEAR = [
    (0, 7), (1, 7), (2, 6), (3, 6), (4, 7), (5, 7), (6, 8), (7, 8),
    (8, 7), (9, 7), (10, 6), (11, 6), (12, 7), (13, 8), (14, 8), (15, 7),
]
BRANCH = [(7, 9), (7, 10), (6, 11), (6, 12)]


def cracked_turf():
    image = load("grass_top.png")
    px = image.load()
    shades = dirt_shades()
    darkest, dark = shades[0], shades[len(shades) // 4]
    for x, y in TEAR:
        px[x, y] = darkest
        # The torn edge: the soil a step lighter on the downhill lip.
        if y + 1 < N and (x, y + 1) not in TEAR:
            px[x, y + 1] = dark
    for x, y in BRANCH:
        px[x, y] = dark
    return image


# The plates' edges on the dried earth: a few irregular cells, the lines
# meeting in threes as a real mud crack's do.
EDGES = [
    # a ring of plates
    (0, 4), (1, 4), (2, 5), (3, 5), (4, 4), (5, 4), (6, 3), (7, 3), (8, 4),
    (9, 4), (10, 5), (11, 5), (12, 4), (13, 4), (14, 3), (15, 3),
    (0, 11), (1, 11), (2, 12), (3, 12), (4, 11), (5, 12), (6, 12), (7, 11),
    (8, 11), (9, 12), (10, 12), (11, 11), (12, 11), (13, 12), (14, 12), (15, 11),
    # the uprights between them
    (4, 5), (4, 6), (5, 7), (5, 8), (4, 9), (4, 10),
    (10, 6), (10, 7), (11, 8), (11, 9), (10, 10),
    (2, 13), (2, 14), (1, 15), (8, 12), (8, 13), (9, 14), (9, 15),
    (13, 13), (13, 14), (14, 15), (7, 2), (7, 1), (8, 0), (13, 2), (12, 1), (12, 0),
]


def toward(c, target, share):
    return tuple(int(round(a + (b - a) * share)) for a, b in zip(c[:3], target[:3])) + (255,)


def cracked_earth():
    image = load("dirt.png")
    px = image.load()
    shades = dirt_shades()
    darkest = shades[0]
    dust = load("sandy_soil.png").load()[8, 8]
    lighter = toward(shades[-1], dust, 0.5)
    for y in range(N):
        for x in range(N):
            px[x, y] = toward(px[x, y], dust, 0.35)
    edges = set(EDGES)
    for x, y in EDGES:
        px[x, y] = darkest
    # The rim of each plate catches the light: the texel just above a
    # crack, where there is plate rather than crack.
    for x, y in EDGES:
        if y > 0 and (x, y - 1) not in edges:
            px[x, y - 1] = lighter
    return image


def main():
    cracked_turf().save(os.path.join(TERRAIN, "cracked_turf_top.png"))
    cracked_earth().save(os.path.join(TERRAIN, "cracked_earth.png"))


if __name__ == "__main__":
    main()
