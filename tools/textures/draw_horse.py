#!/usr/bin/env python3
"""Draws the horse's sheet, assets/textures/animals/horse.png: four by three
tiles of sixteen (hide, head, head mirrored, face; snout, nose, ear, hoof;
fur, and three a horse does not wear).

A dark bay: a red-brown coat darker along the back, black points -- mane,
tail and the legs from the knee down -- and a blaze down the face. The coat
is darker than the bay it replaced so the tack, which is the furniture's
tan leather and white wool, reads against it rather than into it.

The faces of `horse.bbmodel` cut their pieces from these tiles by height
(`tools/models/horse_model.py`), so the coat's shading down a tile is the shading
down the horse. Run from the repository root. Deterministic: the seeds are
fixed.
"""
import random
import sys
from PIL import Image

N = 16


def clamp(v):
    return int(max(0, min(255, round(v))))


def vnoise(rng, cells, n=N):
    """Smooth value noise in [0, 1] that tiles at n pixels."""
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


def blend(c, col, a, shade=1.0):
    return [c[i] * (1 - a) + col[i] * shade * a for i in range(3)]


def to_image(pix, alpha):
    h, w = len(pix), len(pix[0])
    im = Image.new('RGBA', (w, h))
    for y in range(h):
        for x in range(w):
            im.putpixel((x, y), tuple(clamp(v) for v in pix[y][x][:3]) + (alpha[y][x],))
    return im

rng = random.Random(4127)

COAT = (106, 54, 30)       # bay
DORSAL = (82, 42, 24)     # darker along the back
WARM = (124, 66, 38)       # flank catching the light
BLACK = (34, 28, 25)       # mane, tail, points
SKIN = (92, 70, 58)        # muzzle
WHITE = (214, 206, 190)    # the blaze, capped


def coat_cell(seed):
    """Short hair: a soft grain of patches over a gradient that is dark along
    the back (the top rows) and warm over the flank (the middle)."""
    r = random.Random(seed)
    grain = vnoise(r, 4)
    fine = vnoise(r, 8)
    px = [[None] * 16 for _ in range(16)]
    for y in range(16):
        for x in range(16):
            t = y / 15.0
            if t < 0.3:
                base = blend(DORSAL, COAT, t / 0.3)
            elif t < 0.75:
                base = blend(COAT, WARM, (t - 0.3) / 0.45 * 0.6)
            else:
                base = blend(blend(COAT, WARM, 0.6), COAT, (t - 0.75) / 0.25)
            k = 0.9 + 0.14 * grain[y][x] + 0.06 * (fine[y][x] - 0.5)
            px[y][x] = [c * k for c in base]
    return px


def hair_cell(seed, col, streak=0.25):
    """Long hair (mane, tail, black points): straight vertical streaks."""
    r = random.Random(seed)
    cols = [r.uniform(-1, 1) for _ in range(16)]
    noise = vnoise(r, 4)
    px = [[None] * 16 for _ in range(16)]
    for y in range(16):
        for x in range(16):
            k = 1.0 + streak * cols[x] * 0.6 + 0.15 * (noise[y][x] - 0.5)
            px[y][x] = [c * k for c in col]
    return px


def put(sheet, cell, px):
    cx, cy = cell
    for y in range(16):
        for x in range(16):
            if px[y][x] is not None:
                sheet[cy * 16 + y][cx * 16 + x] = px[y][x]


W, H = 64, 48
sheet = [[None] * W for _ in range(H)]

hide = coat_cell(1)
put(sheet, (0, 0), hide)

# The head's side: coat, the eye a dark texel with a lid over it and a
# glint, at (6, 7); the cheek's round a shade darker under it.
head = coat_cell(2)
for y in range(16):
    for x in range(16):
        head[y][x] = blend(head[y][x], COAT, 0.5)
for x in range(4, 10):
    head[9][x] = [c * 0.86 for c in head[9][x]]
head[6][6] = [c * 0.7 for c in head[6][6]]
head[6][7] = [c * 0.78 for c in head[6][7]]
head[7][6] = [24, 18, 16]
head[7][7] = [40, 30, 26]
put(sheet, (1, 0), head)
put(sheet, (2, 0), [row[::-1] for row in head])

# The face: coat, a white blaze two texels wide down the middle, a star
# over it.
face = coat_cell(3)
for y in range(16):
    for x in range(16):
        face[y][x] = blend(face[y][x], COAT, 0.5)
for y in range(1, 16):
    for x in (7, 8):
        face[y][x] = list(WHITE)
for x in range(6, 10):
    face[2][x] = list(WHITE)
    face[3][x] = list(WHITE)
put(sheet, (3, 0), face)

# The muzzle's skin, soft and dark, a little paler toward the lip.
snout = [[None] * 16 for _ in range(16)]
sn = vnoise(random.Random(5), 4)
for y in range(16):
    for x in range(16):
        base = blend(SKIN, (112, 90, 78), y / 15 * 0.6)
        snout[y][x] = [c * (0.92 + 0.12 * sn[y][x]) for c in base]
put(sheet, (0, 1), snout)

# The nose: the same skin, two nostrils (a slit each, two texels high) and
# the line of the mouth under them.
nose = [row[:] for row in snout]
for y in (6, 7):
    nose[y][6] = [22, 16, 14]
    nose[y][9] = [22, 16, 14]
for x in range(6, 10):
    nose[9][x] = [c * 0.7 for c in nose[9][x]]
put(sheet, (1, 1), nose)

# The ear: coat round the rim, the inside dark.
ear = coat_cell(6)
for y in range(3, 15):
    for x in range(6, 10):
        ear[y][x] = [c * 0.45 for c in ear[y][x]]
put(sheet, (2, 1), ear)

# The hoof: dark horn with straight paler streaks, the coronet of black
# hair along its top.
hoof = [[None] * 16 for _ in range(16)]
hr = random.Random(7)
streaks = [hr.uniform(-1, 1) for _ in range(16)]
for y in range(16):
    for x in range(16):
        k = 1.0 + 0.18 * streaks[x]
        hoof[y][x] = [c * k for c in (64, 58, 52)]
for y in range(0, 2):
    for x in range(16):
        hoof[y][x] = list(BLACK)
put(sheet, (3, 1), hoof)

put(sheet, (0, 2), hair_cell(8, BLACK, 0.5))

# The cells nothing on a horse wears stay as they were.
old = Image.open('assets/textures/animals/horse.png').convert('RGBA')
im = to_image([[c if c is not None else [0, 0, 0] for c in row] for row in sheet],
              [[255 if c is not None else 0 for c in row] for row in sheet])
for cy in range(3):
    for cx in range(4):
        if sheet[cy * 16][cx * 16] is None:
            im.paste(old.crop((cx * 16, cy * 16, cx * 16 + 16, cy * 16 + 16)), (cx * 16, cy * 16))
im.save('assets/textures/animals/horse.png')
if len(sys.argv) > 1:
    im.resize((W * 8, H * 8), Image.NEAREST).save(sys.argv[1])
print('ok')
