#!/usr/bin/env python3
"""Draws the year's pictures: assets/textures/seasons/<picture>.<turn>.png.

"Winter is just the normal world with snow, nothing noticeably changes" --
the owner's word on the game before this. A season was a number on the
thermometer and a line on the map where rain turned to snow; the meadow was
the July meadow in January and every oak kept its leaves. These are the
pictures the world wears as the year goes round, and every one of them is a
**recolouring of the picture it replaces** (the pack's rule): the light and
shade of the summer drawing, its silhouette and its holes, with the material
changed. Nothing here is a tint laid over a texel by the shader; the mesher
picks which of these pictures a face wears (`engine::year`).

What is drawn, by what a picture is a picture of:

* **Ground plants** (the turf, its blades, the grasses, ferns, herbs and
  flowers of a temperate meadow and wood): `autumn` -- the green gone to
  straw and tawny, a little olive left in patches -- and `winter`, dead
  brown and grey-brown. A flower's petals fade in autumn and are a dry seed
  head in winter. Berries and hips are left as they are: a bush with fruit
  on it is a thing a player picks, and a picture that hid the fruit would be
  lying about the bush.
* **Broadleaf crowns** (oak, birch, maple, willow, the apple, the
  undergrowth's bush): `autumn` in the tree's own colours, `thin` -- the
  same leaves on a third of the twigs --, `bare` twigs, `bud` -- twigs with
  the first green on them -- and `young`, the summer drawing in a lighter
  green with gaps in it. The twigs are drawn from the tree's own bark
  picture, darker, in straight one-texel strokes that run off one edge and
  on at the other so a crown of them is one net of twigs and not a grid of
  tiles.
* **Conifer crowns**: `snow`, the needles with snow lying in clumps over
  them, for the top of a crown that is under the season's snow line.
* **The meadow's top under a broadleaf crown**: `litter_<tree>`, the autumn
  turf with that tree's fallen leaves lying on it.

Rules kept, from the pixel-textures skill and the owner: no lone texels
(everything that is added comes in patches from smooth noise, or in strokes);
no sine waves or arcs (twigs are straight segments); not too bright (every
palette is scaled to the summer picture's own light, below it rather than
above it, because the summer green is darkened in the world by its climate
tint and these are not); seeded, so a rerun draws the same pictures.

Run from the repository root. Writes the pictures, prints the lines for
`embedded.rs`, and writes a before/after sheet if given a path:

    python tools/textures/draw_seasons.py [sheet.png]
"""
import colorsys
import io
import math
import os
import random
import sys

from PIL import Image, ImageDraw

T = 'assets/textures/'
OUT = 'seasons/'
N = 16


def lum(p):
    return 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]


def clamp(v):
    return int(max(0, min(255, round(v))))


def load(path):
    return Image.open(T + path).convert('RGBA')


def vnoise(rng, cells, n=N):
    """Smooth value noise in [0, 1) that tiles at n texels."""
    g = [[rng.random() for _ in range(cells)] for _ in range(cells)]
    o = [[0.0] * n for _ in range(n)]
    for y in range(n):
        for x in range(n):
            fx, fy = x * cells / n, y * cells / n
            x0, y0 = int(fx) % cells, int(fy) % cells
            tx, ty = fx - int(fx), fy - int(fy)
            tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
            a = g[y0][x0] * (1 - tx) + g[y0][(x0 + 1) % cells] * tx
            b = g[(y0 + 1) % cells][x0] * (1 - tx) + g[(y0 + 1) % cells][(x0 + 1) % cells] * tx
            o[y][x] = a * (1 - ty) + b * ty
    return o


def ranked(field):
    """The noise as ranks in [0, 1): a share of texels is then a share."""
    flat = sorted((field[y][x], x, y) for y in range(N) for x in range(N))
    out = [[0.0] * N for _ in range(N)]
    for i, (_, x, y) in enumerate(flat):
        out[y][x] = i / len(flat)
    return out


def is_green(p):
    """Foliage: a green or blue-green texel with some colour in it."""
    h, s, v = colorsys.rgb_to_hsv(p[0] / 255, p[1] / 255, p[2] / 255)
    return 0.15 <= h <= 0.52 and s > 0.16 and v > 0.08


def is_petal(p):
    """A flower's colour: saturated and neither green nor the brown of a stalk."""
    h, s, v = colorsys.rgb_to_hsv(p[0] / 255, p[1] / 255, p[2] / 255)
    if is_green(p):
        return False
    brownish = 0.03 <= h <= 0.14 and v < 0.62 and s < 0.75
    white = s < 0.18 and v > 0.7
    return (s > 0.3 and not brownish) or white


def mean_lum(img, pick):
    px = img.load()
    vals = [lum(px[x, y]) for y in range(N) for x in range(N) if px[x, y][3] > 0 and pick(px[x, y])]
    return sum(vals) / len(vals) if vals else 1.0


def scaled(colour, target):
    """A palette colour brought to a luminance."""
    k = target / max(1.0, lum(colour))
    return [c * k for c in colour]


def recolour_green(img, palettes, seed, light, petals=None, keep=lambda p: False):
    """Every green texel to one of `palettes` by smooth patches, keeping its own
    light (its luminance over the picture's mean green). `light` is the share
    of the summer picture's mean the new middle is set to. `petals` says what
    a flower's colour becomes: a function of the texel, or None to keep it."""
    rng = random.Random(seed)
    field = ranked(vnoise(rng, 4))
    mean = mean_lum(img, is_green)
    out = img.copy()
    src, dst = img.load(), out.load()
    for y in range(N):
        for x in range(N):
            p = src[x, y]
            if p[3] == 0 or keep(p):
                continue
            if is_green(p):
                rel = max(0.55, min(1.2, lum(p) / mean))
                v = field[y][x]
                acc = 0.0
                colour = palettes[-1][1]
                for share, c in palettes:
                    acc += share
                    if v < acc:
                        colour = c
                        break
                c = scaled(colour, mean * light)
                dst[x, y] = tuple(clamp(c[i] * rel) for i in range(3)) + (p[3],)
            elif petals is not None and is_petal(p):
                dst[x, y] = petals(p) + (p[3],)
    return out


def faded(p):
    """A petal past its best: half its colour gone, washed pale toward the
    straw round it rather than darkened -- a dark head on a pale stalk went
    black down the mip chain (`every_cutout_picture_keeps_its_colour_...`)."""
    l = lum(p)
    grey = [p[i] * 0.55 + l * 0.45 for i in range(3)]
    k = max(1.0, 128.0 / max(1.0, lum(grey)))
    return tuple(clamp(c * min(k, 1.6)) for c in grey)


def seed_head(p):
    """A petal in winter: the dry head left on the stalk."""
    l = lum(p)
    base = (140, 114, 84)
    return tuple(clamp(base[i] * max(0.7, min(1.15, l / 150))) for i in range(3))


# -- the meadow and the wood floor ------------------------------------------

AUTUMN_GROUND = [(0.18, (134, 132, 62)), (0.52, (190, 164, 70)), (0.30, (178, 136, 62))]
WINTER_GROUND = [(0.40, (140, 116, 84)), (0.30, (128, 116, 98)), (0.30, (114, 94, 70))]

# Every picture a temperate meadow or wood grows, by file. The grasses of the
# steppe, the dunes, the tundra and the tropics are not here: they are straw
# or grey-green all year already, and a savanna is dry in every season this
# year has (see `engine::year` for which ground turns at all).
GROUND = [
    'terrain/grass_top.png', 'terrain/grass_side.png', 'terrain/grass_edge.png',
    'terrain/mown_turf_top.png', 'plants/turf_blades.png', 'plants/grass_mesh.png',
    'plants/high_grass.png', 'plants/high_grass_top.png', 'plants/fern.png',
    'plants/fern_frond.png', 'plants/bracken.png', 'plants/flower_leaves.png',
    'plants/flower.png', 'plants/poppy.png', 'plants/cornflower.png',
    'plants/bluebell.png', 'plants/buttercup.png', 'plants/yarrow.png',
    'plants/thistle.png', 'plants/plantain.png', 'plants/nettle.png',
    'plants/nettle_top.png', 'plants/fireweed.png', 'plants/fireweed_top.png',
    'plants/timothy.png', 'plants/bluegrass.png', 'plants/horsetail.png',
    'plants/strawberry.png', 'plants/strawberry_bare.png', 'plants/cloudberry.png',
    'plants/cloudberry_leaves.png', 'plants/bilberry.png', 'plants/bilberry_bare.png',
    'plants/berry_bush.png', 'plants/bare_bush.png', 'plants/rosehip_bush.png',
    'plants/reeds.png', 'plants/cattail_top.png',
]

# Fruit is the bush's news, not its leaves': kept in every season.
FRUIT = {'plants/strawberry.png', 'plants/cloudberry.png', 'plants/bilberry.png',
         'plants/berry_bush.png', 'plants/rosehip_bush.png'}


# **Dead grass is paler than live grass, not darker.** Every winter picture
# was the summer drawing's light times 1.05, and a meadow's grasses are drawn
# dark green: the tuft and the tall grass came out a mean of (96, 81, 63) --
# a fifth darker than the green they replaced in linear light, and a quarter
# of the savanna's straw. Standing in the snow at dusk they were near-black
# stalks, which the owner took for a light that did not reach them. Straw
# and dead winter grass reflect two or three times what green leaves do; so
# a winter plant is never drawn darker than this, a grey-brown straw the
# herbs of the meadow (timothy, yarrow, plantain) were already about, and
# still well under the savanna's sunlit straw and the pack's highlight cap.
WINTER_PLANT_FLOOR = 118.0


def ground_turns(path, seed):
    img = load(path)
    fruit = path in FRUIT
    keep = (lambda p: not is_green(p) and is_petal(p)) if fruit else (lambda p: False)
    autumn = recolour_green(img, AUTUMN_GROUND, seed, 1.28, petals=None if fruit else faded, keep=keep)
    winter_light = 1.05
    # The meadow's stalks and herbs; not a bush's dead leaves, which hang on
    # through a winter brown and dark, nor a berry's leaves round its fruit.
    if path.startswith('plants/') and 'bush' not in path and 'berry' not in path:
        winter_light = max(winter_light, WINTER_PLANT_FLOOR / mean_lum(img, is_green))
    winter = recolour_green(img, WINTER_GROUND, seed + 1, winter_light, petals=None if fruit else seed_head, keep=keep)
    return {'autumn': autumn, 'winter': winter}


# -- the broadleaf crowns -----------------------------------------------------

# name: (summer picture, bark picture, autumn palette, twig colour, bud colour)
CROWNS = {
    'leaves': ('plants/leaves.png', 'terrain/log_side.png',
               [(0.35, (188, 138, 52)), (0.30, (156, 92, 42)), (0.35, (178, 156, 66))],
               (86, 68, 52), (128, 150, 66)),
    'birch_leaves': ('plants/birch_leaves.png', 'terrain/log_side.png',
                     [(0.5, (204, 164, 54)), (0.3, (188, 170, 72)), (0.2, (150, 140, 64))],
                     (96, 64, 54), (150, 146, 70)),
    'maple_leaves': ('plants/maple_leaves.png', 'terrain/log_side.png',
                     [(0.45, (176, 56, 30)), (0.35, (198, 100, 34)), (0.20, (200, 150, 54))],
                     (88, 66, 56), (150, 74, 50)),
    'willow_leaves': ('plants/willow_leaves.png', 'terrain/willow_log_side.png',
                      [(0.55, (172, 160, 82)), (0.45, (182, 148, 64))],
                      (104, 90, 58), (150, 170, 80)),
    'bush_leaves': ('plants/bush_leaves.png', 'terrain/log_side.png',
                    [(0.5, (160, 72, 42)), (0.5, (152, 112, 50))],
                    (84, 66, 52), (124, 146, 64)),
    # The desert poplar: the turanga's gold, on the willow's bark. Last, so
    # every crown before it keeps the seed it was drawn with.
    'poplar_leaves': ('plants/poplar_leaves.png', 'terrain/willow_log_side.png',
                      [(0.6, (214, 178, 52)), (0.4, (196, 156, 48))],
                      (120, 110, 92), (150, 166, 108)),
}

YOUNG = [(0.6, (126, 168, 62)), (0.4, (150, 178, 74))]
MAPLE_YOUNG = [(0.6, (150, 110, 56)), (0.4, (128, 150, 62))]
# A dead leaf left on a winter crown: the autumn colour dried to a dull
# brown, a little grey -- an oak's leaves in January, not October's gold.
WITHERED = (132, 98, 62)


def line(mask, x0, y0, x1, y1):
    """A straight stroke, one texel wide, wrapping round the picture's edges."""
    dx, dy = abs(x1 - x0), -abs(y1 - y0)
    sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
    err = dx + dy
    while True:
        mask[y0 % N][x0 % N] = 1
        if x0 == x1 and y0 == y1:
            return
        e2 = 2 * err
        if e2 >= dy:
            err += dy
            x0 += sx
        if e2 <= dx:
            err += dx
            y0 += sy


def twig_mask(seed):
    """A net of twigs: a few long strokes that turn at joints, and short side
    twigs off them. Straight segments only -- a curve on sixteen texels is a
    staircase, and an arc was "смайлик" -- wrapping at the edges so the faces
    of a crown join into one net."""
    rng = random.Random(seed)
    mask = [[0] * N for _ in range(N)]
    for _ in range(3):
        x, y = rng.randrange(N), rng.randrange(N)
        angle = rng.uniform(0, 2 * math.pi)
        for _ in range(3):
            length = rng.randint(4, 7)
            nx = round(x + math.cos(angle) * length)
            ny = round(y + math.sin(angle) * length)
            line(mask, x, y, nx, ny)
            # A side twig from the joint, short and at a wide angle.
            if rng.random() < 0.8:
                side = angle + rng.choice((-1, 1)) * rng.uniform(0.7, 1.1)
                sl = rng.randint(2, 4)
                line(mask, nx, ny, round(nx + math.cos(side) * sl), round(ny + math.sin(side) * sl))
            x, y = nx, ny
            angle += rng.uniform(-0.6, 0.6)
    return mask


def twig_colour(bark, x, y, mid):
    """The bark's own light at this texel, in the twig's colour."""
    p = bark.getpixel((x, y))
    rel = max(0.75, min(1.2, lum(p) / mean_lum(bark, lambda q: True)))
    return tuple(clamp(c * rel) for c in mid)


def bare(name, seed):
    _, bark_path, _, twig, _ = CROWNS[name]
    bark = load(bark_path)
    mask = twig_mask(seed)
    out = Image.new('RGBA', (N, N), twig + (0,))
    for y in range(N):
        for x in range(N):
            if mask[y][x]:
                out.putpixel((x, y), twig_colour(bark, x, y, twig) + (255,))
    return out, mask


def crown_turns(name, seed):
    summer_path, _, palette, twig, bud = CROWNS[name]
    summer = load(summer_path)
    autumn = recolour_green(summer, palette, seed, 1.1)
    twigs, mask = bare(name, seed + 7)

    # Thin: the autumn leaves on about a third of the crown, in patches, over
    # the twigs.
    rng = random.Random(seed + 11)
    left = ranked(vnoise(rng, 4))
    thin = twigs.copy()
    for y in range(N):
        for x in range(N):
            p = autumn.getpixel((x, y))
            if p[3] > 0 and left[y][x] < 0.38:
                thin.putpixel((x, y), p)

    # Bud: the first green along the twigs -- clumps of two to four texels
    # where a twig is, never a texel on its own.
    rng = random.Random(seed + 13)
    swell = ranked(vnoise(rng, 8))
    buds = twigs.copy()
    for y in range(N):
        for x in range(N):
            near = any(mask[(y + dy) % N][(x + dx) % N] for dx in (-1, 0, 1) for dy in (-1, 0, 1))
            on = mask[y][x]
            if (on or near) and swell[y][x] > 0.86 and (on or swell[y][x] > 0.93):
                l = 0.85 + 0.3 * (swell[y][x] - 0.86) / 0.14
                buds.putpixel((x, y), tuple(clamp(c * l) for c in bud) + (255,))

    # Young: the summer drawing in a fresher green, a quarter of it not out
    # yet, the twigs showing there.
    young_palette = MAPLE_YOUNG if name == 'maple_leaves' else YOUNG
    fresh = recolour_green(summer, young_palette, seed + 17, 0.98)
    rng = random.Random(seed + 19)
    out_yet = ranked(vnoise(rng, 4))
    if name == 'maple_leaves':
        # The maple's summer picture is already red (the owner's "осенние
        # кленовые листья"), so `recolour_green` finds nothing green in it:
        # its young leaves are its own picture, lightened toward green.
        fresh = summer.copy()
        for y in range(N):
            for x in range(N):
                p = summer.getpixel((x, y))
                if p[3]:
                    l = lum(p) / mean_lum(summer, lambda q: q[3] > 0)
                    c = scaled((128, 146, 60) if out_yet[y][x] < 0.5 else (150, 112, 58), 118)
                    fresh.putpixel((x, y), tuple(clamp(c[i] * max(0.6, min(1.2, l))) for i in range(3)) + (255,))
    young = twigs.copy()
    for y in range(N):
        for x in range(N):
            p = fresh.getpixel((x, y))
            if p[3] > 0 and out_yet[y][x] < 0.72:
                young.putpixel((x, y), p)

    if name == 'maple_leaves':
        # Autumn on a red maple is the red going to orange and gold.
        autumn = summer.copy()
        rng = random.Random(seed + 23)
        field = ranked(vnoise(rng, 4))
        mean = mean_lum(summer, lambda q: True)
        for y in range(N):
            for x in range(N):
                p = summer.getpixel((x, y))
                if p[3]:
                    rel = max(0.6, min(1.2, lum(p) / mean))
                    c = (204, 108, 34) if field[y][x] < 0.45 else ((210, 156, 52) if field[y][x] < 0.75 else (176, 60, 30))
                    c = scaled(c, mean * 1.25)
                    autumn.putpixel((x, y), tuple(clamp(c[i] * rel) for i in range(3)) + (255,))
        thin = twigs.copy()
        for y in range(N):
            for x in range(N):
                p = autumn.getpixel((x, y))
                if p[3] > 0 and left[y][x] < 0.38:
                    thin.putpixel((x, y), p)

    # Bare: the owner's "просто сделай листву чуть редкую и под цвет" -- a
    # winter crown is the crown thinned, not a cube of twigs and nothing
    # else. Dead leaves hang on (an oak keeps them all winter), so the cube
    # keeps a little under half its leaves in patches, withered to the dull
    # brown of the autumn colour gone dry, with the twigs showing between.
    # Twigs alone read as a cube of sticks; this reads as a wintering tree.
    rng = random.Random(seed + 29)
    kept = ranked(vnoise(rng, 4))
    mean = mean_lum(autumn, lambda q: q[3] > 0)
    winter = twigs.copy()
    for y in range(N):
        for x in range(N):
            p = autumn.getpixel((x, y))
            if p[3] > 0 and kept[y][x] < 0.45:
                rel = max(0.7, min(1.15, lum(p) / mean))
                c = scaled(WITHERED, mean * 0.95)
                winter.putpixel((x, y), tuple(clamp(c[i] * rel) for i in range(3)) + (255,))

    return {'autumn': autumn, 'thin': thin, 'bare': winter, 'bud': buds, 'young': young}


# -- a bare crown as crossed planes -------------------------------------------
#
# A bare crown drawn as cubes of the `bare` picture read as "a stack of boxes"
# (the owner, at a winter wood): six faces of twigs a cell, the faces lined
# up in a grid, and the edges of every cube showing as straight lines of
# twig. So a crown cell in its bare months is two crossed planes, as a plant
# is (`mesh::bare_crown`), and these are the pictures for them: limbs that
# come in at the bottom edge and grow up and out, forking as they go, with
# empty air round them. Drawn for a plane and not a face: nothing in them
# wraps sideways (a plane's left and right edges stand inside the crown, not
# against the next face), but they wrap top to bottom, so the cell above
# carries on the limbs this one hands up -- a crown of them is branches
# climbing through it rather than one sprig a cell.


def plane_mask(seed, droop=False):
    """Limbs from the bottom edge, growing up and out and forking: straight
    segments only, as the cube's twigs. The first segment of each limb is two
    texels wide; everything after it one. Returns the mask, with 2 where the
    limb is thick, and how many texels it covers. A willow's hang down, which
    is the same drawing turned over."""
    for attempt in range(64):
        rng = random.Random(seed * 101 + attempt)
        mask = [[0] * N for _ in range(N)]

        def put(x, y, value=1):
            mask[y % N][x % N] = max(mask[y % N][x % N], value)

        def stroke(x0, y0, x1, y1, value=1):
            # Bresenham, wrapped both ways: the plane of the next cell along
            # the same diagonal, and the one above, carry the limb on.
            dx, dy = abs(x1 - x0), -abs(y1 - y0)
            sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
            err = dx + dy
            while True:
                put(x0, y0, value)
                if x0 == x1 and y0 == y1:
                    return
                e2 = 2 * err
                if e2 >= dy:
                    err += dy
                    x0 += sx
                if e2 <= dx:
                    err += dx
                    y0 += sy

        # From near the middle of the bottom edge, one leaning each way: a
        # fork, which a crown is made of. Started near the sides they ran off
        # one edge and on at the other and stood as two posts in a frame.
        starts = [rng.randint(5, 7), rng.randint(9, 11)]
        for start in starts:
            x, y = start, N - 1
            # Up and away from the middle of the picture: a crown's limbs
            # fan out, they do not stand in it like posts (the first draw
            # leaned them a quarter of this and read as sticks).
            lean = (-1 if start < 8 else 1) * rng.uniform(0.3, 0.6)
            thick = True
            while y > -1:
                length = rng.randint(3, 5)
                nx = round(x + math.sin(lean) * length)
                ny = round(y - math.cos(lean) * length)
                stroke(x, y, nx, ny, 2 if thick else 1)
                if thick:
                    # The limb's second texel, on its lit side.
                    stroke(x - 1, y, nx - 1, ny, 2)
                    thick = False
                # A side twig off the joint, out at a wide angle.
                if rng.random() < 0.75:
                    side = lean + rng.choice((-1, 1)) * rng.uniform(0.6, 1.1)
                    sl = rng.randint(3, 6)
                    sx_, sy_ = round(nx + math.sin(side) * sl), round(ny - math.cos(side) * sl)
                    stroke(nx, ny, sx_, sy_)
                    # ...and a twig off that, shorter still.
                    if rng.random() < 0.4:
                        tip = side + rng.choice((-1, 1)) * rng.uniform(0.4, 0.7)
                        stroke(sx_, sy_, round(sx_ + math.sin(tip) * 3), round(sy_ - math.cos(tip) * 3))
                x, y = nx, ny
                lean = max(-0.8, min(0.8, lean + rng.uniform(-0.3, 0.3)))
        covered = sum(1 for row in mask for v in row if v)
        # A third of the first draw's twigs: at 52..76 texels a plane, two
        # planes a cell and four or five cells deep, a winter oak came out a
        # brown fleece with no sky in it -- dead leaves, not bare boughs.
        if 34 <= covered <= 46:
            break
    if droop:
        mask = mask[::-1]
    return mask, covered


def plane_twigs(name, seed):
    _, bark_path, _, twig, _ = CROWNS[name]
    bark = load(bark_path)
    mask, _ = plane_mask(seed, droop=name == 'willow_leaves')
    out = Image.new('RGBA', (N, N), twig + (0,))
    for y in range(N):
        for x in range(N):
            if mask[y][x]:
                c = twig_colour(bark, x, y, twig)
                # The thick limb's left texel catches the light, its right one
                # is in its own shade: a limb with a side to it, not a stripe.
                if mask[y][x] == 2:
                    lit = x + 1 < N and mask[y][x + 1] == 2
                    c = tuple(clamp(v * (1.08 if lit else 0.86)) for v in c)
                out.putpixel((x, y), c + (255,))
    return out, mask


def near_mask(mask, x, y, reach=1):
    return any(
        0 <= x + dx < N and mask[(y + dy) % N][x + dx]
        for dx in range(-reach, reach + 1)
        for dy in range(-reach, reach + 1)
    )


def without_lone(img, base):
    """Takes away every texel `img` added over `base` that has fewer than two
    added or twig neighbours: a leaf hanging alone in the air is a dot."""
    out = img.copy()
    for y in range(N):
        for x in range(N):
            p, b = img.getpixel((x, y)), base.getpixel((x, y))
            if p[3] and p != b:
                friends = sum(
                    1
                    for dx in (-1, 0, 1)
                    for dy in (-1, 0, 1)
                    if (dx or dy) and 0 <= x + dx < N and img.getpixel((x + dx, (y + dy) % N))[3]
                )
                if friends < 2:
                    out.putpixel((x, y), b)
    return out


def plane_turns(name, seed, crown):
    """The planes' three turns: `twigs_bare`, `twigs_thin` -- the tree's own
    autumn leaves in clumps along the twigs, a third of the cube's -- and
    `twigs_bud`, the first green in clumps along them. `crown` is the cube's
    turns, whose autumn and bud colours these take."""
    _, _, _, twig, bud = CROWNS[name]
    twigs, mask = plane_twigs(name, seed)

    rng = random.Random(seed + 3)
    left = ranked(vnoise(rng, 4))
    autumn = crown['autumn']
    thin = twigs.copy()
    for y in range(N):
        for x in range(N):
            # Only where the autumn picture has a leaf: its holes are black
            # under their nought alpha, and drawn opaque they were soot.
            leaf = autumn.getpixel((x, y))
            if left[y][x] < 0.42 and leaf[3] and near_mask(mask, x, y) and not mask[y][x]:
                thin.putpixel((x, y), leaf[:3] + (255,))
    thin = without_lone(thin, twigs)

    rng = random.Random(seed + 5)
    swell = ranked(vnoise(rng, 8))
    buds = twigs.copy()
    for y in range(N):
        for x in range(N):
            if near_mask(mask, x, y) and swell[y][x] > 0.84:
                l = 0.85 + 0.3 * (swell[y][x] - 0.84) / 0.16
                buds.putpixel((x, y), tuple(clamp(c * l) for c in bud) + (255,))
    buds = without_lone(buds, twigs)
    return {'twigs_bare': twigs, 'twigs_thin': thin, 'twigs_bud': buds}


def apples_on_planes(turns):
    """The fruiting apple's planes: the oak-leaf planes with the apples of
    the cube picture where they hang, each joined to the nearest twig by a
    stalk of twig -- an apple in the air beside a branch is not on the tree."""
    fruit = load('plants/apple_leaves.png')
    apples = [(x, y) for y in range(N) for x in range(N) if fruit.getpixel((x, y))[3] and fruit.getpixel((x, y))[0] > fruit.getpixel((x, y))[1] + 50]
    out = {}
    bare = turns['twigs_bare']
    twig_at = [(x, y) for y in range(N) for x in range(N) if bare.getpixel((x, y))[3]]
    stalk = bare.getpixel(twig_at[0])
    for turn, img in turns.items():
        img = img.copy()
        done = set()
        for (ax, ay) in apples:
            if (ax // 4, ay // 4) in done:
                continue
            done.add((ax // 4, ay // 4))
            # The stalk: from the apple's top to the nearest twig, straight.
            tx, ty = min(twig_at, key=lambda t: (t[0] - ax) ** 2 + (t[1] - ay) ** 2)
            steps = max(abs(tx - ax), abs(ty - ay))
            for k in range(steps + 1):
                sx = round(ax + (tx - ax) * k / max(steps, 1))
                sy = round(ay + (ty - ay) * k / max(steps, 1))
                if not img.getpixel((sx, sy))[3]:
                    img.putpixel((sx, sy), stalk)
        for (ax, ay) in apples:
            img.putpixel((ax, ay), fruit.getpixel((ax, ay)))
        out[turn] = img
    return out


# -- snow on the turf's side ----------------------------------------------------
#
# A turf with snow lying on it showed the summer's cut down its side -- soil,
# roots and green strands -- under a white field ("корни выглядят не по
# сезону"). Snow on the top of a bank comes over the brow: these are the side
# and the riser with a cap of it, two to four rows deep in runs a few columns
# wide, a step darker where it sits on the turf, over the winter picture's own
# rows -- so nothing green is left on a side under snow.


def snowed(winter, seed):
    snow = load('terrain/snow.png')
    rng = random.Random(seed)
    field = vnoise(rng, 4)
    smean = mean_lum(snow, lambda q: True)
    out = winter.copy()
    # The cap's depth a column: two to four rows, from smooth noise along the
    # top, so it changes in runs and never by one column alone.
    depth = [2 + min(2, int(field[0][x] * 3.0)) for x in range(N)]
    for x in range(N):
        for y in range(depth[x]):
            s = snow.getpixel((x, y))
            under = y == depth[x] - 1
            rel = max(0.85, min(1.06, lum(s) / smean)) * (0.86 if under else 1.0)
            out.putpixel((x, y), tuple(clamp(c * rel) for c in (196, 202, 210)) + (255,))
    return out


def with_apples(turns):
    """The apple tree's fruiting crown: the oak-leaf crown's turns with the
    apples laid back over them, in every season -- an apple is a thing to
    pick, and a crown that hid it would be lying."""
    fruit = load('plants/apple_leaves.png')
    out = {}
    for turn, img in turns.items():
        img = img.copy()
        for y in range(N):
            for x in range(N):
                p = fruit.getpixel((x, y))
                if p[3] and p[0] > p[1] + 50:
                    img.putpixel((x, y), p)
        out[turn] = img
    return out


# -- snow on a conifer --------------------------------------------------------

def snowy(path, seed):
    """Needles with snow lying on them in clumps: about half the top, the
    snow drawn from the snow block's own light, held under its brightness."""
    img = load(path)
    snow = load('terrain/snow.png')
    rng = random.Random(seed)
    big, small = vnoise(rng, 4), vnoise(rng, 8)
    field = ranked([[0.55 * big[y][x] + 0.45 * small[y][x] for x in range(N)] for y in range(N)])
    smean = mean_lum(snow, lambda q: True)
    out = img.copy()
    for y in range(N):
        for x in range(N):
            if field[y][x] < 0.62:
                s = snow.getpixel((x, y))
                # The lower edge of a clump, where it sits on the needles, a
                # step darker: a clump with no underside is a white decal.
                under = field[(y + 1) % N][x] >= 0.62
                rel = max(0.85, min(1.06, lum(s) / smean)) * (0.84 if under else 1.0)
                out.putpixel((x, y), tuple(clamp(c * rel) for c in (196, 202, 210)) + (255,))
    return out


# -- fallen leaves on the meadow -----------------------------------------------

LITTER = {
    'leaves': [(0.5, (150, 98, 44)), (0.5, (124, 78, 40))],
    'birch_leaves': [(0.6, (196, 158, 56)), (0.4, (172, 140, 58))],
    'maple_leaves': [(0.5, (178, 66, 32)), (0.5, (196, 112, 40))],
    'willow_leaves': [(0.6, (170, 150, 76)), (0.4, (150, 120, 60))],
}


def litter_on(grass_autumn, tree, seed):
    leaves = load('plants/leaf_litter.png')
    rng = random.Random(seed)
    field = ranked(vnoise(rng, 4))
    mean = mean_lum(leaves, lambda q: q[3] > 0)
    out = grass_autumn.copy()
    for y in range(N):
        for x in range(N):
            p = leaves.getpixel((x, y))
            if p[3]:
                rel = max(0.6, min(1.2, lum(p) / mean))
                palette = LITTER[tree]
                c = palette[0][1] if field[y][x] < palette[0][0] else palette[1][1]
                c = scaled(c, lum(c) * 0.86)
                out.putpixel((x, y), tuple(clamp(c[i] * rel) for i in range(3)) + (255,))
    return out


# -- writing ------------------------------------------------------------------

def save(img, base, turn):
    """`seasons/<base without .png>.<turn>.png`, as small as the pixels allow."""
    rel = OUT + base[:-4] + '.' + turn + '.png'
    os.makedirs(os.path.dirname(T + rel), exist_ok=True)
    colours = img.getcolors(256)
    if colours is not None:
        # A palette with the alpha in it: a fifth of the bytes of RGBA for
        # pictures of a few dozen colours, and the same pixels.
        pal = img.convert('RGBA').quantize(colors=len(colours), method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
        if list(pal.convert('RGBA').getdata()) == list(img.getdata()):
            img = pal
    buf = io.BytesIO()
    img.save(buf, 'PNG', optimize=True)
    with open(T + rel, 'wb') as f:
        f.write(buf.getvalue())
    return rel


def main():
    written = []  # (base, turn, image)
    for i, path in enumerate(GROUND):
        for turn, img in ground_turns(path, 1000 + i * 10).items():
            written.append((path, turn, img))
    crown_imgs = {}
    for i, name in enumerate(CROWNS):
        turns = crown_turns(name, 2000 + i * 50)
        crown_imgs[name] = turns
        for turn, img in turns.items():
            written.append((CROWNS[name][0], turn, img))
    for turn, img in with_apples(crown_imgs['leaves']).items():
        written.append(('plants/apple_leaves.png', turn, img))
    planes = {}
    for i, name in enumerate(CROWNS):
        planes[name] = plane_turns(name, 5000 + i * 50, crown_imgs[name])
        for turn, img in planes[name].items():
            written.append((CROWNS[name][0], turn, img))
    for turn, img in apples_on_planes(planes['leaves']).items():
        written.append(('plants/apple_leaves.png', turn, img))
    # The snowed sides: over the winter turn where there is one (the meadow's
    # turf), else over the picture itself (the dry turf is straw all year).
    for i, path in enumerate(['terrain/grass_side.png', 'terrain/grass_edge.png',
                              'terrain/dry_turf_side.png', 'terrain/dry_turf_edge.png']):
        winter = next((img for base, turn, img in written if base == path and turn == 'winter'), None)
        written.append((path, 'snowed', snowed(winter if winter is not None else load(path), 6000 + i)))
    for i, path in enumerate(['plants/fir_needles.png', 'plants/pine_needles.png']):
        written.append((path, 'snow', snowy(path, 3000 + i)))
    grass_autumn = next(img for base, turn, img in written if base == 'terrain/grass_top.png' and turn == 'autumn')
    for i, tree in enumerate(LITTER):
        written.append(('terrain/grass_top.png', 'litter_' + {'leaves': 'oak'}.get(tree, tree.replace('_leaves', '')), litter_on(grass_autumn, tree, 4000 + i)))

    names = []
    for base, turn, img in written:
        names.append(save(img, base, turn))
    print('// ' + str(len(names)) + ' pictures')
    for rel in names:
        print('    ("%s", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures/%s"))),' % (rel, rel))

    if len(sys.argv) > 1:
        # One row a summer picture: it, then every turn drawn from it.
        rows = {}
        for base, turn, img in written:
            rows.setdefault(base, []).append((turn, img))
        # Several sheets of a handful of rows each, so every one can be looked
        # at at its full size: `<sheet>.0.png`, `<sheet>.1.png`, ...
        s = 8 * N
        width = 1 + max(len(v) for v in rows.values())
        items_all = list(rows.items())
        per = 7
        for page in range(0, len(items_all), per):
            chunk = items_all[page:page + per]
            sheet = Image.new('RGBA', (width * (s + 8) + 8, len(chunk) * (s + 22) + 8), (60, 60, 60, 255))
            d = ImageDraw.Draw(sheet)
            for r, (base, turns) in enumerate(chunk):
                y = 8 + r * (s + 22)
                items = [('summer', load(base))] + turns
                for c, (turn, img) in enumerate(items):
                    x = 8 + c * (s + 8)
                    sheet.alpha_composite(img.resize((s, s), Image.NEAREST), (x, y))
                    label = (base.split('/')[-1][:-4] + ' ' if c == 0 else '') + turn
                    d.text((x, y + s + 2), label[:24], fill=(235, 235, 235, 255))
            sheet.save(sys.argv[1][:-4] + '.%d.png' % (page // per))


if __name__ == '__main__':
    main()
