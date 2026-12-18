#!/usr/bin/env python3
"""Lays the soils' pictures out again: assets/textures/soils/*.png.

"Рендзина и другие почвы текстурированы горизонтальными слоями; на
повёрнутых гранях слои выглядят неправильно, а ряд блоков даёт явный
повтор." Each soil was drawn as a profile -- podzol's bleached band over
its rust line, permafrost's ice lenses, the clods of the dirt picture
lying in rows -- and a profile is a picture of a *whole* bank, not of one
block of it. Stamped on every block it is a stripe a block apart down
every cut, the same stripe across every top, and on rendzina, which is
laid at a random quarter turn (`types::texture_turns`), the stripe stood
on end on one block in four.

**A recolouring, not a new drawing** (the pack's rule): every picture here
is exactly the pixels it was, moved. Each soil's texels are sorted by
brightness and dealt out again by the rank of one shared pattern, so the
palette, the share of every colour and the picture's mean are what the
artist chose; only where the colours lie changes.

**The pattern has no up and no edge.** Clods are cells of a Voronoi on the
16x16 torus, so a clod running off one side comes in at the other and two
blocks side by side show no seam; the cracks between them are broken, so
no line runs the width of a block for the eye to find again on the next
one; and the brightest texels -- rendzina's chalk, podzol's bleached
grains, permafrost's ice -- are chips of one to three
texels scattered through it, not a band. Nothing in it is longer one way
than the other, so a quarter turn is the same soil.

Every soil gets its own seed, so a bank of loam beside a bank of
chernozem does not repeat the same clods in two colours.

Run from the repository root:  python tools/textures/draw_soils.py
It reads and writes the pictures in place, and it is idempotent: the
output depends on the sorted texels alone, so a second run gives the same
bytes.
"""

import random
import sys
from pathlib import Path

from PIL import Image

SIZE = 16
# Not solonchak: its picture is a crust of salt polygons, drawn with no up
# already, and dealt out as clods it was a crust no longer.
SOILS = [
    "andosol", "chernozem", "gley", "laterite", "loam", "loess",
    "permafrost", "podzol", "rendzina",
]


def luminance(p):
    return 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]


def torus_distance(a, b):
    dx = abs(a[0] - b[0])
    dy = abs(a[1] - b[1])
    dx = min(dx, SIZE - dx)
    dy = min(dy, SIZE - dy)
    return (dx * dx + dy * dy) ** 0.5


def pattern(seed, chips):
    """A brightness rank for every texel: clods, broken cracks, chips."""
    rng = random.Random(seed)
    sites = [(rng.uniform(0, SIZE), rng.uniform(0, SIZE)) for _ in range(16)]
    tone = [rng.uniform(0.25, 0.8) for _ in sites]
    value = {}
    for y in range(SIZE):
        for x in range(SIZE):
            centre = (x + 0.5, y + 0.5)
            near = sorted((torus_distance(centre, s), i) for i, s in enumerate(sites))
            (d0, i0), (d1, _) = near[0], near[1]
            v = tone[i0] + rng.uniform(-0.04, 0.04)
            # A crack where two clods meet -- on two texels in three, so
            # the gaps between clods never join into a line across.
            if d1 - d0 < 0.55 and rng.random() < 0.66:
                v = rng.uniform(0.0, 0.15)
            value[(x, y)] = v
    # The chips: the brightest texels in clusters of one to three, each
    # cluster turned at random so the set of them has no direction.
    placed = 0
    steps = [(1, 0), (0, 1), (-1, 0), (0, -1)]
    while placed < chips:
        x, y = rng.randrange(SIZE), rng.randrange(SIZE)
        for _ in range(min(rng.choice([1, 2, 2, 3]), chips - placed)):
            if value[(x, y)] < 1.0:
                value[(x, y)] = 1.0 + rng.random()
                placed += 1
            dx, dy = rng.choice(steps)
            x, y = (x + dx) % SIZE, (y + dy) % SIZE
    return value


def relaid(image, seed):
    pixels = [image.getpixel((x, y)) for y in range(SIZE) for x in range(SIZE)]
    lum = [luminance(p) for p in pixels]
    mean = sum(lum) / len(lum)
    spread = (sum((v - mean) ** 2 for v in lum) / len(lum)) ** 0.5
    # As many chips as the picture has texels standing well out of it.
    chips = sum(1 for v in lum if v > mean + 1.5 * spread)
    ranks = pattern(seed, chips)
    order = sorted(ranks, key=lambda at: (ranks[at], at))
    colours = sorted(pixels, key=lambda p: (luminance(p), p))
    out = Image.new("RGBA", (SIZE, SIZE))
    for at, colour in zip(order, colours):
        out.putpixel(at, colour)
    return out


def main():
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(".")
    folder = root / "assets" / "textures" / "soils"
    for i, name in enumerate(SOILS):
        path = folder / f"{name}.png"
        image = Image.open(path).convert("RGBA")
        assert image.size == (SIZE, SIZE), f"{path} is not {SIZE}x{SIZE}"
        relaid(image, 0x50_11 + 977 * i).save(path)
        print(f"relaid {path}")


if __name__ == "__main__":
    main()
