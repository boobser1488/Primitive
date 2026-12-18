#!/usr/bin/env python3
"""Draws the two sheets the map is sketched from: assets/map/paper.png and
assets/map/ink.png.

**The paper** is what the whole page is drawn on, explored or not: a warm
parchment, 256 texels square and tiling, so the map can lay it under the
land at any offset (`ui::map_sketch`). Two things make it paper rather than
a flat colour, and neither of them is a dot: a slow mottle -- the uneven
tone of a hide or a rag sheet, a few steps of lightness across a hand's
width -- and fibres, short straight strokes a shade off the ground in
every direction. A speckle of single texels was the first thing tried for
grain on every surface in this game and it reads as peas ("горошек") every
time; a fibre is a line, and a sheet of them reads as something that was
pressed.

**The ink sheet** is the stamps the land is drawn with and the marks drawn
over it: 32-texel cells, eight to a row.

    row 0   mountains, four on bare rock and four under snow
    row 1   four broad crowns, two firs, two bushes
    row 2   four tufts of grass
    row 3   cairn, blaze, bag, spawn

Every one of them is strokes: a mountain is a roof -- two lines to a peak,
the slope away from the light hatched with lines parallel to the lit one,
which is how a hand draws a hill without drawing a hill. A crown is a ring
and a wash with its shadow side hatched. A tuft is three strokes from one
root. They are filled where they are solid, with the paper's own tone or
a wash, so that a row of them stacked north to south overlaps the way a
row of hills does, the nearer in front.

Drawn eight times over and brought down with a box filter, which is what
gives a stroke a soft edge without a blur; every stroke a little off
straight, its ends a little off where they were aimed, from one fixed seed
-- the same files every run, so a diff of the pictures is a diff of this
script.

Run from the repository root:  python tools/textures/draw_map_sheets.py
"""

import math
import os
import random

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, os.pardir, os.pardir, "assets", "map")

SIDE = 256
CELL = 32
SS = 8  # supersampling

PAPER = (229, 214, 182)
INK = (66, 47, 32)
ROCK_FILL = (214, 200, 172)
SNOW_FILL = (244, 240, 229)
CROWN = (150, 158, 104)
CROWN_DARK = (112, 124, 80)
FIR = (118, 132, 86)
STONE = (184, 176, 160)
BARK = (122, 92, 62)
BLAZE = (226, 198, 140)
BAG = (170, 70, 52)
FLAG = (196, 72, 52)


# ---- the paper ----

def periodic_noise(rng, period, cells):
    """Value noise on a lattice of `cells` a side that wraps at `period`."""
    lattice = [[rng.random() for _ in range(cells)] for _ in range(cells)]

    def at(x, y):
        fx, fy = x / period * cells, y / period * cells
        x0, y0 = int(math.floor(fx)), int(math.floor(fy))
        tx, ty = fx - x0, fy - y0
        # Smoothstep: the lattice must not show as a grid of creases.
        tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
        a = lattice[y0 % cells][x0 % cells]
        b = lattice[y0 % cells][(x0 + 1) % cells]
        c = lattice[(y0 + 1) % cells][x0 % cells]
        d = lattice[(y0 + 1) % cells][(x0 + 1) % cells]
        return (a * (1 - tx) + b * tx) * (1 - ty) + (c * (1 - tx) + d * tx) * ty

    return at


def draw_paper():
    rng = random.Random(1907)
    octaves = [(periodic_noise(rng, SIDE, 4), 0.55), (periodic_noise(rng, SIDE, 8), 0.3),
               (periodic_noise(rng, SIDE, 16), 0.15)]
    warmth = periodic_noise(rng, SIDE, 4)
    image = Image.new("RGB", (SIDE, SIDE))
    px = image.load()
    for y in range(SIDE):
        for x in range(SIDE):
            n = sum(f(x, y) * w for f, w in octaves) - 0.5
            w = warmth(x, y) - 0.5
            # Five steps of lightness each way at most: a mottle, not stains.
            shift = n * 10.0
            px[x, y] = (
                round(PAPER[0] + shift + w * 3.0),
                round(PAPER[1] + shift),
                round(PAPER[2] + shift - w * 4.0),
            )
    # Fibres, on a canvas eight times the size so their edges are soft;
    # drawn at every wrapped copy of their position so the sheet tiles.
    big = image.resize((SIDE * SS // 2, SIDE * SS // 2), Image.NEAREST).convert("RGBA")
    layer = Image.new("RGBA", big.size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    scale = SS // 2
    for _ in range(900):
        x, y = rng.uniform(0, SIDE), rng.uniform(0, SIDE)
        length = rng.uniform(4.0, 14.0)
        angle = rng.uniform(0, math.pi)
        dark = rng.random() < 0.6
        tone = (120, 96, 66, rng.randint(14, 26)) if dark else (250, 242, 222, rng.randint(18, 34))
        dx, dy = math.cos(angle) * length / 2, math.sin(angle) * length / 2
        for ox in (-SIDE, 0, SIDE):
            for oy in (-SIDE, 0, SIDE):
                a = ((x - dx + ox) * scale, (y - dy + oy) * scale)
                b = ((x + dx + ox) * scale, (y + dy + oy) * scale)
                draw.line([a, b], fill=tone, width=max(1, scale // 2))
    big = Image.alpha_composite(big, layer)
    return big.resize((SIDE, SIDE), Image.BOX).convert("RGB")


# ---- the ink ----

class Cell:
    """One 32-texel cell of the ink sheet, drawn at SS times its size."""

    def __init__(self, sheet, index, rng):
        self.sheet = sheet
        self.index = index
        self.rng = rng
        self.image = Image.new("RGBA", (CELL * SS, CELL * SS), (0, 0, 0, 0))
        self.draw = ImageDraw.Draw(self.image)

    def p(self, x, y):
        return (x * SS, y * SS)

    def jitter(self, point, amount=0.35):
        return (point[0] + self.rng.uniform(-amount, amount), point[1] + self.rng.uniform(-amount, amount))

    def stroke(self, a, b, width=1.1, colour=INK, alpha=235):
        """A pen line from a to b: aimed at both ends and missing a little,
        and bowed a little through a middle point, never curved."""
        a, b = self.jitter(a), self.jitter(b)
        mid = ((a[0] + b[0]) / 2 + self.rng.uniform(-0.25, 0.25), (a[1] + b[1]) / 2 + self.rng.uniform(-0.25, 0.25))
        points = [self.p(*a), self.p(*mid), self.p(*b)]
        self.draw.line(points, fill=colour + (alpha,), width=round(width * SS), joint="curve")

    def fill(self, points, colour, alpha=255):
        self.draw.polygon([self.p(*q) for q in points], fill=colour + (alpha,))

    def ring(self, centre, radius, sides, wobble, width, colour=INK, alpha=235, fill=None):
        """A closed outline of `sides` straight strokes round a centre --
        a crown or a stone. Straight pieces, so it is drawn rather than
        turned on a lathe."""
        points = []
        start = self.rng.uniform(0, math.tau)
        for i in range(sides):
            angle = start + i * math.tau / sides
            r = radius * (1 + self.rng.uniform(-wobble, wobble))
            points.append((centre[0] + math.cos(angle) * r, centre[1] + math.sin(angle) * r * 0.92))
        if fill is not None:
            self.fill(points, fill[0], fill[1])
        for i in range(sides):
            self.stroke(points[i], points[(i + 1) % sides], width, colour, alpha)
        return points

    def done(self):
        small = self.image.resize((CELL, CELL), Image.BOX)
        x, y = (self.index % 8) * CELL, (self.index // 8) * CELL
        self.sheet.alpha_composite(small, (x, y))


def mountain(cell, peaks, snow):
    """One roof or two: lit slope on the left (the light is from the
    north-west, as the map's own shading has it), hatched slope on the
    right, a paper fill so the one in front hides the one behind."""
    for (apex_x, apex_y, half, base_y) in peaks:
        left, right = (apex_x - half, base_y), (apex_x + half * 1.08, base_y)
        apex = (apex_x, apex_y)
        cell.fill([left, apex, right], SNOW_FILL if snow else ROCK_FILL, 255)
        # The shaded flank, hatched with lines parallel to the lit one.
        lines = 5 if not snow else 3
        for i in range(1, lines + 1):
            t = i / (lines + 1)
            # A point along the right flank, and a line from it down and to
            # the left, parallel to the left flank, stopping at the base.
            top = (apex[0] + (right[0] - apex[0]) * t, apex[1] + (right[1] - apex[1]) * t)
            if snow and t < 0.45:
                continue
            slope = ((left[0] - apex[0]), (left[1] - apex[1]))
            run = (base_y - top[1]) / max(slope[1], 1e-6)
            foot = (top[0] + slope[0] * run * 0.55, top[1] + slope[1] * run * 0.55)
            cell.stroke(top, foot, 0.8, INK, 170)
        cell.stroke(left, apex, 1.25)
        cell.stroke(apex, right, 1.25)
        if snow:
            # The snow line: a short broken stroke across the shoulders.
            y = apex[1] + (base_y - apex[1]) * 0.42
            cell.stroke((apex[0] - half * 0.38, y + 0.6), (apex[0] - half * 0.05, y - 0.3), 0.7, INK, 150)
            cell.stroke((apex[0] + half * 0.08, y - 0.2), (apex[0] + half * 0.42, y + 0.5), 0.7, INK, 150)


def crown(cell, centre, radius):
    points = cell.ring(centre, radius, 9, 0.12, 1.05, fill=(CROWN, 235))
    # The shadow side, south-east, hatched with three short strokes.
    for i in range(3):
        t = (i + 1) / 4
        a = (centre[0] + radius * (0.15 + t * 0.6), centre[1] + radius * (0.75 - t * 0.5))
        b = (a[0] - radius * 0.35, a[1] + radius * 0.35)
        cell.stroke(a, b, 0.7, CROWN_DARK + (), 220)
    # The trunk, a tick under the crown.
    bottom = max(q[1] for q in points)
    cell.stroke((centre[0] + 0.3, bottom - 0.4), (centre[0] + 0.2, bottom + radius * 0.45), 1.0)


def fir(cell, x, top, bottom, half):
    left, right = (x - half, bottom), (x + half, bottom)
    cell.fill([left, (x, top), right], FIR, 240)
    cell.stroke(left, (x, top), 1.0)
    cell.stroke((x, top), right, 1.0)
    cell.stroke(left, right, 0.9, INK, 200)
    for i in range(2):
        t = 0.4 + i * 0.25
        y = top + (bottom - top) * t
        w = half * t * 0.9
        cell.stroke((x - w, y + 1.0), (x, y - 0.6), 0.7, INK, 160)
        cell.stroke((x, y - 0.6), (x + w, y + 1.0), 0.7, INK, 160)
    cell.stroke((x, bottom), (x + 0.2, bottom + 3.0), 1.0)


def tuft(cell, x, y, spread, height):
    for angle in (-spread, 0.0, spread):
        tip = (x + math.sin(angle) * height, y - math.cos(angle) * height)
        cell.stroke((x, y), tip, 0.9, INK, 190)


def draw_ink():
    rng = random.Random(4471)
    sheet = Image.new("RGBA", (SIDE, SIDE), (0, 0, 0, 0))

    shapes = [
        [(15.5, 7.0, 10.5, 25.0)],
        [(14.0, 9.5, 11.5, 25.0)],
        [(11.0, 10.0, 8.0, 25.0), (19.5, 6.5, 9.5, 25.5)],
        [(17.0, 8.0, 9.0, 25.0), (10.5, 12.0, 7.0, 25.5)],
    ]
    for i, peaks in enumerate(shapes):
        cell = Cell(sheet, i, rng)
        mountain(cell, peaks, snow=False)
        cell.done()
    for i, peaks in enumerate(shapes):
        cell = Cell(sheet, 4 + i, rng)
        mountain(cell, peaks, snow=True)
        cell.done()

    for i, (cx, cy, r) in enumerate([(16, 15, 9.5), (15.5, 16, 10.5), (16.5, 15.5, 8.8), (16, 14.5, 10.0)]):
        cell = Cell(sheet, 8 + i, rng)
        crown(cell, (cx, cy), r)
        cell.done()
    for i, (top, half) in enumerate([(4.0, 7.0), (6.0, 6.0)]):
        cell = Cell(sheet, 12 + i, rng)
        fir(cell, 16.0, top, 25.0, half)
        cell.done()
    for i in range(2):
        cell = Cell(sheet, 14 + i, rng)
        crown(cell, (13.0 + i, 18.0), 6.0)
        crown(cell, (20.0 - i, 19.5), 5.0)
        cell.done()

    for i, (spread, height) in enumerate([(0.42, 7.0), (0.55, 6.0), (0.35, 8.0), (0.5, 6.5)]):
        cell = Cell(sheet, 16 + i, rng)
        tuft(cell, 16.0, 22.0, spread, height)
        cell.done()

    # Cairn: three stones, wide, smaller, smallest.
    cell = Cell(sheet, 24, rng)
    for (cx, cy, rx) in [(16.0, 22.0, 8.5), (15.5, 15.0, 6.0), (16.5, 9.5, 4.0)]:
        cell.ring((cx, cy), rx, 8, 0.1, 1.1, fill=(STONE, 255))
    cell.done()

    # Blaze: a trunk with the pale cut down it, and the stub of a crown.
    cell = Cell(sheet, 25, rng)
    cell.fill([(12.0, 29.0), (12.5, 4.0), (19.5, 4.0), (20.0, 29.0)], BARK, 250)
    cell.fill([(14.3, 22.0), (14.6, 9.0), (17.4, 9.0), (17.7, 22.0)], BLAZE, 255)
    cell.stroke((12.0, 29.0), (12.5, 4.0), 1.2)
    cell.stroke((20.0, 29.0), (19.5, 4.0), 1.2)
    cell.stroke((14.6, 9.0), (17.4, 9.0), 0.8, INK, 200)
    cell.stroke((14.3, 22.0), (17.7, 22.0), 0.8, INK, 200)
    cell.done()

    # Bag: a sack tied at the neck.
    cell = Cell(sheet, 26, rng)
    body = [(9.0, 27.0), (7.5, 21.0), (9.5, 14.5), (13.5, 11.5), (18.5, 11.5), (22.5, 14.5), (24.5, 21.0), (23.0, 27.0)]
    cell.fill(body, BAG, 255)
    for i in range(len(body)):
        cell.stroke(body[i], body[(i + 1) % len(body)], 1.1)
    cell.fill([(13.5, 11.5), (12.5, 6.5), (19.5, 6.5), (18.5, 11.5)], BAG, 255)
    cell.stroke((13.5, 11.5), (12.5, 6.5), 1.0)
    cell.stroke((18.5, 11.5), (19.5, 6.5), 1.0)
    cell.stroke((12.5, 6.5), (19.5, 6.5), 1.0)
    cell.stroke((12.8, 11.0), (19.2, 11.0), 1.4)
    cell.done()

    # Spawn: a pennant on a pole, where the world was entered.
    cell = Cell(sheet, 27, rng)
    cell.fill([(11.5, 5.0), (24.0, 9.0), (11.5, 13.5)], FLAG, 255)
    cell.stroke((11.5, 5.0), (24.0, 9.0), 1.0)
    cell.stroke((24.0, 9.0), (11.5, 13.5), 1.0)
    cell.stroke((11.0, 4.0), (11.5, 28.0), 1.4)
    cell.stroke((7.5, 28.0), (15.5, 28.0), 1.0)
    cell.done()

    return sheet


def main():
    os.makedirs(OUT, exist_ok=True)
    draw_paper().save(os.path.join(OUT, "paper.png"), optimize=True)
    draw_ink().save(os.path.join(OUT, "ink.png"), optimize=True)
    print("wrote", os.path.normpath(OUT))


if __name__ == "__main__":
    main()
