#!/usr/bin/env python3
"""Draws the squirrel, the turtle, the six snakes and the ostrich:
assets/textures/animals/{squirrel,turtle,grass_snake,adder,sand_viper,cobra,
python,rat_snake,ostrich}.png, and the five pictures that came with them --
the nuts, the turtle's shell, the ostrich's egg, a squirrel's cache and an
ostrich's scrape.

**Recoloured, not redrawn**, the house rule `draw_fauna.py` states: each tile
takes the grain of the nearest cousin's and keeps its light and shade under a
new colour. What is drawn is what no cousin has, and for a snake that is most
of what matters -- its back:

* **The pattern runs down the middle of the hide picture and across its
  middle rows**, because that is where a snake's lengths are cut from
  (`Part::cuts`, written by the model's generator): the top of each length is
  the picture's middle columns at the place along the body the length is, and
  its sides are the middle rows. So a zigzag drawn down columns 6 to 9 is a
  zigzag down the snake's back, length after length, with no seam where one
  length meets the next -- the picture repeats every sixteen texels and so
  does the pattern.
* **The eye is one texel**, drawn so (`voxel_eyes.py` leaves it alone).

Run from anywhere; deterministic.
"""

import os
import random
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from draw_fauna import (  # noqa: E402
    ANTLER, EAR, FACE, FUR, HEAD, HEAD_M, HIDE, HOOF, HORN, NOSE, SNOUT, T, TUSK,
    blank, colour, put, save, sheet, solid_like, tile, write_sheet,
)


def grain(src, slot, rgb, contrast=1.0):
    return colour(solid_like(tile(src, slot)), rgb, contrast)


def eye(t, x, y, rgb=(18, 14, 12)):
    put(t, x, y, rgb)
    return t


def side_head(src, rgb, eye_at=(10, 5), mouth=None, mouth_rgb=(40, 30, 24), contrast=0.9):
    head = grain(src, HIDE, rgb, contrast)
    if mouth is not None:
        put(head, 0, mouth, mouth_rgb, T, 1)
    eye(head, *eye_at)
    return head


def squirrel():
    fox = sheet("fox")
    red, cream, dark = (168, 78, 40), (232, 214, 178), (60, 36, 26)
    head = side_head(fox, red, eye_at=(10, 5))
    head[11:, :, :3] = grain(fox, HIDE, cream, 0.5)[11:, :, :3]
    eye(head, 10, 5)
    face = grain(fox, HIDE, red, 0.8)
    face[10:, :, :3] = grain(fox, HIDE, cream, 0.5)[10:, :, :3]
    nose = grain(fox, HIDE, cream, 0.5)
    put(nose, 7, 3, dark, 2, 1)
    ear = grain(fox, HIDE, red, 1.0)
    # The tufts: the top third of an ear dark, which is the squirrel's own
    # mark at a distance.
    put(ear, 0, 0, dark, T, 5)
    brush = colour(solid_like(tile(fox, FUR)), (182, 86, 42), 1.3)
    # Paler guard hairs on the brush: a squirrel's tail is lighter at the edge.
    rng = random.Random(25)
    for _ in range(18):
        put(brush, rng.randint(0, T - 1), rng.randint(0, T - 1), (214, 128, 70))
    write_sheet("squirrel", {
        HIDE: grain(fox, HIDE, red, 1.1),
        HEAD: head,
        HEAD_M: head[:, ::-1].copy(),
        FACE: face,
        SNOUT: grain(fox, HIDE, cream, 0.6),
        NOSE: nose,
        EAR: ear,
        HOOF: grain(fox, HIDE, dark, 0.9),
        FUR: brush,
    })


def turtle():
    frog = sheet("frog")
    skin, shell, line, rim = (112, 116, 74), (102, 92, 50), (58, 50, 28), (178, 150, 84)
    # **The shell in plates**: a base of the frog's grain gone olive-brown,
    # with the seams between the scutes drawn dark every five texels and a
    # light ring in each plate -- what makes a dome of boxes read as a shell
    # and not as a brown stone.
    plates = grain(frog, HIDE, shell, 0.8)
    for k in (0, 5, 10, 15):
        put(plates, 0, k, line, T, 1)
        put(plates, k, 0, line, 1, T)
    for cx in (2, 7, 12):
        for cy in (2, 7, 12):
            put(plates, cx, cy, (132, 118, 66), 2, 2)
    head = side_head(frog, skin, eye_at=(11, 4), mouth=9)
    face = grain(frog, HIDE, skin, 0.8)
    put(face, 6, 4, (34, 30, 22), 1, 1)
    put(face, 9, 4, (34, 30, 22), 1, 1)
    scales = grain(frog, HIDE, (96, 102, 64), 1.0)
    for y in range(0, T, 3):
        put(scales, 0, y, (74, 80, 48), T, 1)
    write_sheet("turtle", {
        HIDE: plates,
        HEAD: head,
        HEAD_M: head[:, ::-1].copy(),
        FACE: face,
        SNOUT: grain(frog, HIDE, skin, 0.8),
        NOSE: face.copy(),
        HOOF: scales,
        # The shell's rim and the plastron under it: yellow horn.
        FUR: grain(frog, HIDE, rim, 0.6),
    })


def snake(name, src, back, belly, pattern, head_rgb=None, extra=None):
    """A snake's sheet: the back with its pattern (see the module note), a
    head with a one-texel eye and a mouth, the face, and the belly in the fur
    slot. `pattern(t)` draws on the hide; `extra(tiles)` adds the species' own
    tile (the grass snake's patches, the cobra's hood, the viper's horns)."""
    # The hare's fine grain at under half its contrast: scales, which are
    # smooth at this size, and not fur -- and not the frog's spots, which on a
    # snake read as a pattern it has not got.
    hide = grain(src, HIDE, back, 0.45)
    pattern(hide)
    head_rgb = head_rgb or back
    head = side_head(src, head_rgb, eye_at=(11, 5), mouth=9, mouth_rgb=tuple(max(0, c - 50) for c in head_rgb), contrast=0.45)
    face = grain(src, HIDE, head_rgb, 0.45)
    put(face, 6, 6, (20, 16, 14))
    put(face, 9, 6, (20, 16, 14))
    tiles = {
        HIDE: hide,
        HEAD: head,
        HEAD_M: head[:, ::-1].copy(),
        FACE: face,
        SNOUT: grain(src, HIDE, head_rgb, 0.7),
        NOSE: face.copy(),
        FUR: grain(src, HIDE, belly, 0.5),
    }
    if extra:
        extra(tiles)
    write_sheet(name, tiles)


def grass_snake():
    src = sheet("hare")

    def plain(t):
        # A few dark flecks down the flanks, and nothing on the back: the
        # plainest snake there is, which is half of how it is told.
        rng = random.Random(7)
        for _ in range(10):
            put(t, rng.randint(0, T - 1), rng.choice((6, 9)), (44, 48, 34))

    def patches(tiles):
        # **The two yellow patches behind the head**, in the ear slot: the
        # model wears them on the neck's sides. The one mark that says "no
        # venom", and it has to be read before anything else is.
        ear = grain(src, HIDE, (232, 202, 64), 0.4)
        put(ear, 0, 0, (30, 28, 22), T, 2)
        put(ear, 0, 14, (30, 28, 22), T, 2)
        tiles[EAR] = ear

    snake("grass_snake", src, (78, 84, 58), (206, 204, 188), plain, extra=patches)


def adder():
    src = sheet("hare")

    def zigzag(t):
        # **The zigzag**, down columns 6..9 with a period of four, so it runs
        # unbroken from one length to the next; and a row of dark spots along
        # the flanks (rows 7 and 8).
        for v in range(T):
            k = v % 4
            cols = {0: (6, 7), 1: (7, 8), 2: (8, 9), 3: (7, 8)}[k]
            for c in cols:
                put(t, c, v, (26, 22, 20))
        for u in range(1, T, 4):
            put(t, u, 7, (40, 34, 30), 2, 2)

    snake("adder", src, (150, 142, 128), (90, 84, 78), zigzag, head_rgb=(140, 130, 116))


def sand_viper():
    src = sheet("hare")
    rng = random.Random(29)

    def speckled(t):
        # Sand with sand on it: pale saddles across the back, dark flecks.
        for v in range(0, T, 4):
            put(t, 6, v, (226, 206, 160), 4, 2)
        for _ in range(26):
            put(t, rng.randint(0, T - 1), rng.randint(0, T - 1), (150, 124, 84))

    def horns(tiles):
        # **The horns over the eyes**: a dark tan, in the horn slot.
        tiles[HORN] = grain(src, HIDE, (122, 94, 60), 0.6)

    snake("sand_viper", src, (206, 182, 128), (224, 210, 172), speckled, extra=horns)


def cobra():
    src = sheet("hare")

    def banded(t):
        # Plain brown, with a faint darker band every eight texels.
        for v in range(0, T, 8):
            put(t, 0, v, (82, 62, 38), T, 1)

    def hood(tiles):
        # **The hood's back, with the spectacles**: two pale rings joined by
        # a bar, in the horn slot, which the model's hood wears behind -- the
        # mark a person sees on a reared cobra from behind, and the front
        # wears the pale throat with its dark bands (the fur slot).
        h = grain(src, HIDE, (112, 86, 52), 0.7)
        for cx in (4, 10):
            put(h, cx - 1, 6, (226, 210, 168), 4, 1)
            put(h, cx - 1, 9, (226, 210, 168), 4, 1)
            put(h, cx - 1, 7, (226, 210, 168), 1, 2)
            put(h, cx + 2, 7, (226, 210, 168), 1, 2)
            put(h, cx, 7, (30, 24, 20), 2, 2)
        put(h, 7, 7, (226, 210, 168), 2, 1)
        tiles[HORN] = h
        throat = grain(src, HIDE, (214, 196, 150), 0.5)
        for y in (4, 8):
            put(throat, 0, y, (60, 44, 30), T, 2)
        tiles[FUR] = throat

    snake("cobra", src, (112, 86, 52), (214, 196, 150), banded, extra=hood)


def python():
    src = sheet("hare")

    def blotched(t):
        # **The blotches**: big brown saddles outlined in black down the back
        # and along the flanks, the pattern the eye reads as "python" before
        # it has measured anything.
        for v in range(1, T, 6):
            put(t, 5, v, (26, 20, 16), 6, 4)
            put(t, 6, v + 1, (106, 72, 40), 4, 2)
        for u in range(3, T, 6):
            put(t, u, 6, (26, 20, 16), 3, 4)
            put(t, u + 1, 7, (96, 64, 36), 1, 2)

    def head_mark(tiles):
        # The dark arrow on the crown, in the ear slot, worn by the top of the
        # head.
        crown = grain(src, HIDE, (168, 136, 84), 0.6)
        for i in range(6):
            put(crown, 7 - i // 2, 3 + i, (54, 40, 26), 2 + i, 1)
        tiles[EAR] = crown

    snake("python", src, (170, 138, 84), (222, 206, 160), blotched, head_rgb=(160, 128, 78), extra=head_mark)


def rat_snake():
    src = sheet("hare")

    def striped(t):
        # Long and dark, with two faint stripes down it.
        put(t, 5, 0, (86, 90, 62), 1, T)
        put(t, 10, 0, (86, 90, 62), 1, T)

    snake("rat_snake", src, (62, 64, 46), (196, 188, 150), striped)


def ostrich():
    fowl = sheet("fowl")
    black, white, skin, beak = (34, 30, 28), (236, 230, 216), (188, 150, 140), (214, 176, 146)
    head = side_head(fowl, (128, 116, 104), eye_at=(10, 5), contrast=0.8)
    # A big eye: an ostrich's is the biggest of any land animal's, so it gets
    # a pale ring round the one dark texel.
    for (x, y) in ((9, 4), (10, 4), (11, 4), (9, 5), (11, 5), (9, 6), (10, 6), (11, 6)):
        put(head, x, y, (188, 172, 150))
    eye(head, 10, 5)
    nose = grain(fowl, HIDE, beak, 0.6)
    put(nose, 4, 9, (96, 70, 56), 8, 1)
    write_sheet("ostrich", {
        HIDE: grain(fowl, HIDE, black, 1.2),
        HEAD: head,
        HEAD_M: head[:, ::-1].copy(),
        FACE: grain(fowl, HIDE, (128, 116, 104), 0.8),
        SNOUT: grain(fowl, HIDE, skin, 0.7),
        NOSE: nose,
        # The plumes: the white of the wings and the tail.
        EAR: grain(fowl, HIDE, white, 0.6),
        HOOF: grain(fowl, HIDE, (196, 136, 124), 0.9),
        FUR: grain(fowl, HIDE, white, 0.8),
    })


# ---- the items and the blocks ----

def nuts():
    """A handful of hazelnuts and acorns, on a clear square."""
    t = blank()
    shell, dark, cup = (156, 102, 52), (98, 60, 30), (122, 112, 62)
    for (x, y) in ((3, 8), (8, 5), (9, 10)):
        put(t, x, y, shell, 4, 4)
        put(t, x + 1, y - 1, shell, 2, 1)
        put(t, x, y + 3, dark, 4, 1)
        put(t, x + 1, y, (190, 134, 74))
    put(t, 8, 4, cup, 4, 2)
    save(Image.fromarray(np.round(t).astype(np.uint8), "RGBA"), os.path.join("food", "nuts.png"))


def turtle_shell():
    """A turtle's shell, top down, on a clear square: the plates of the
    living animal's own hide tile."""
    t = blank()
    rim, plate, seam = (178, 150, 84), (110, 98, 54), (58, 50, 28)
    put(t, 3, 2, rim, 10, 12)
    put(t, 2, 4, rim, 12, 8)
    put(t, 4, 3, plate, 8, 10)
    put(t, 3, 5, plate, 10, 6)
    for x in (6, 9):
        put(t, x, 3, seam, 1, 10)
    for y in (6, 9):
        put(t, 3, y, seam, 10, 1)
    save(Image.fromarray(np.round(t).astype(np.uint8), "RGBA"), os.path.join("hide", "turtle_shell.png"))


def ostrich_egg():
    """An ostrich egg: cream, faintly pitted, big."""
    t = blank()
    cream, shade, pit = (238, 228, 200), (204, 192, 160), (220, 208, 176)
    put(t, 4, 2, cream, 8, 12)
    put(t, 3, 4, cream, 10, 8)
    put(t, 5, 1, cream, 6, 1)
    put(t, 5, 14, shade, 6, 1)
    put(t, 10, 4, shade, 2, 8)
    for (x, y) in ((6, 4), (8, 7), (5, 9), (9, 11), (7, 12)):
        put(t, x, y, pit)
    save(Image.fromarray(np.round(t).astype(np.uint8), "RGBA"), os.path.join("food", "ostrich_egg.png"))


def squirrel_cache():
    """A scuff of turned leaves over bare earth, with the tip of a nut."""
    rng = random.Random(845)
    t = blank()
    for y in range(T):
        for x in range(T):
            m = 74 + rng.randint(-8, 8)
            put(t, x, y, (m + 12, m - 4, m - 22))
    for _ in range(26):
        x, y = rng.randint(0, T - 2), rng.randint(0, T - 2)
        shade = rng.choice(((150, 96, 40), (170, 120, 50), (122, 84, 40), (110, 104, 52)))
        put(t, x, y, shade, 2, 1)
    put(t, 9, 7, (156, 102, 52), 2, 2)
    save(Image.fromarray(np.round(t).astype(np.uint8), "RGBA"), os.path.join("terrain", "squirrel_cache.png"))


def ostrich_nest():
    """An ostrich's scrape: dry sand kicked into a ring."""
    rng = random.Random(847)
    t = blank()
    for y in range(T):
        for x in range(T):
            m = rng.randint(-10, 10)
            put(t, x, y, (196 + m, 172 + m, 120 + m))
    for _ in range(12):
        put(t, rng.randint(0, T - 1), rng.randint(0, T - 1), (150, 128, 84))
    save(Image.fromarray(np.round(t).astype(np.uint8), "RGBA"), os.path.join("terrain", "ostrich_nest.png"))


if __name__ == "__main__":
    for draw in (
        squirrel, turtle, grass_snake, adder, sand_viper, cobra, python, rat_snake, ostrich,
        nuts, turtle_shell, ostrich_egg, squirrel_cache, ostrich_nest,
    ):
        draw()
