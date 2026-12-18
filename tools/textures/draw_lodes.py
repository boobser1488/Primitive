# Ore in its host rock, gossan and the malachite float (`lode`).
#
#   python tools/textures/draw_lodes.py [preview-dir]
#
# Every ore keeps one shape in every host, so the same lode reads as the same
# lode in granite and in limestone; the host is the host rock's own finished
# picture, untouched outside the ore. Seeded, so a rerun draws the same files.
# Uses the pixel-textures skill's helpers (`.claude/skills/pixel-textures`).
import os, sys, math, random
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
os.chdir(ROOT)
sys.path.insert(0, os.path.join(ROOT, '.claude', 'skills', 'pixel-textures'))
from texlib import *

S = sys.argv[1] if len(sys.argv) > 1 else None

# Host groups in `lode::Host` order. 0 is the plain stone, whose picture is
# the ore's own file (and its icon in the pack).
HOSTS = [
    ('stone', 'terrain/stone.png'),
    ('granite', 'terrain/granite.png'),
    ('limestone', 'terrain/limestone.png'),
    ('sandstone', 'terrain/sandstone.png'),
    ('shale', 'rocks/shale.png'),
    ('volcanic', 'rocks/andesite.png'),
]
ORES = ['coal', 'copper', 'tin', 'iron']
# Which rocks each ore lies in (`lode::fits`): only these are drawn, since
# no other pairing exists in a world or passes `is_known_block`.
FITS = {
    'coal': ['stone', 'limestone', 'sandstone', 'shale'],
    'copper': ['stone', 'granite', 'limestone', 'volcanic'],
    'tin': ['stone', 'granite'],
    'iron': [h for (h, _) in HOSTS],
}


def wrapd(ax, ay, bx, by):
    dx = abs(ax - bx); dy = abs(ay - by)
    return math.hypot(min(dx, N - dx), min(dy, N - dy))


def seg_dist(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * vx + (py - ay) * vy) / (vx * vx + vy * vy)))
    return math.hypot(px - ax - t * vx, py - ay - t * vy)


def blob_field(centres, rng, rough=0.35, cells=4):
    """A lumpy field: >0 inside. Wraps, so a face tiles."""
    nz = vnoise(rng, cells)
    f = [[-9.0] * N for _ in range(N)]
    for y in range(N):
        for x in range(N):
            best = -9.0
            for (cx, cy, r) in centres:
                best = max(best, (r - wrapd(x + 0.5, y + 0.5, cx, cy)) / r)
            f[y][x] = best + (nz[y][x] - 0.5) * rough
    return f


def lit(f, x, y):
    """Light from the upper left over a field: positive is lit."""
    g = lambda xx, yy: f[yy % N][xx % N]
    return (g(x - 1, y - 1) - g(x + 1, y + 1)) * 0.5


def shade(col, k):
    return [c * k for c in col]


# ---- the four ores as masks and colours over any host ----

def coal(host, rng):
    px = [row[:] for row in host]
    # **Lumps and lenses, not a ruled band.** The first picture was a seam
    # straight across the face at the same height on both edges, so a wall
    # of coal tiled into one seam -- and every block of it read as two
    # pressed black stripes with a ruler ("угольную руду перерисуй она
    # слишком ровная", 2026-10-30). Coal in a face is irregular: fat lenses
    # that pinch out, smaller lumps beside them, the black broken along its
    # cleat into blocky edges. A lumpy field of different-sized bodies
    # (`blob_field`, wrapped, so a face still tiles without a seam at its
    # edge) is cut to whole pixels and then squared off along the cleat.
    # **Flat lenses along the bedding, not round blobs**: round bodies of
    # three sizes read as a paw print. Each body is long and thin and lies a
    # little off the level (cx, cy, half length, half thickness, tilt), and
    # no two are the same length, so no shape repeats across the face.
    # Placed off any pattern a face reads into: a pair side by side over a
    # wide one is a smiling face ("смайлик", the rule written beside the
    # water), so the biggest lens runs long and low across one corner, the
    # next stands high on the far side, and the small ones sit at heights
    # neither of those has.
    lenses = [(9.5, 4.5, 5.6, 1.65, -0.34), (2.0, 9.0, 3.1, 1.45, -0.55),
              (8.0, 11.5, 4.0, 1.65, -0.22), (13.5, 14.0, 1.8, 0.9, -0.40)]
    nz = vnoise(random.Random(31), 8)
    f = [[-9.0] * N for _ in range(N)]
    for y in range(N):
        for x in range(N):
            best = -9.0
            for (cx, cy, a, b, t) in lenses:
                dx = (x + 0.5 - cx + N / 2) % N - N / 2
                dy = (y + 0.5 - cy + N / 2) % N - N / 2
                u, w = dx * math.cos(t) + dy * math.sin(t), -dx * math.sin(t) + dy * math.cos(t)
                best = max(best, 1.0 - math.hypot(u / a, w / b))
            f[y][x] = best + (nz[y][x] - 0.5) * 0.7
    tone = vnoise(random.Random(32), 4)
    for y in range(N):
        for x in range(N):
            v = f[y][x]
            # The cleat: a body's edge snaps to the nearer of two directions,
            # so it ends in steps and corners rather than a smooth curve.
            if (x + 2 * y) % 5 == 0:
                v -= 0.08
            if v > 0.0:
                l = lit(f, x, y)
                base = [30, 29, 33] if tone[y][x] > 0.45 else [22, 21, 25]
                k = 1.0 + max(-0.2, min(0.25, l * 0.9))
                px[y][x] = shade(base, k)
            elif v > -0.28:
                # The rock beside the coal is stained by it, a rim of soot.
                px[y][x] = blend(px[y][x], [44, 41, 43], 0.5)
    # Vitreous glints on the lit faces of the larger bodies: short streaks of
    # two along the cleat, never a lone dot.
    for (x, y) in [(8, 4), (1, 8), (7, 11)]:
        if f[y][x] > 0.2 and f[y][(x + 1) % N] > 0.2:
            px[y][x] = [84, 84, 94]
            px[y][(x + 1) % N] = [62, 62, 70]
    return px


def copper(host, rng):
    px = [row[:] for row in host]
    # Malachite along a crack: green blebs strung on one fracture, with the
    # host stained a little green round them (the oxidised edge of the lode).
    centres = [(2.5, 12.5, 1.6), (5.5, 9.5, 2.0), (8.0, 8.0, 1.6), (11.5, 5.5, 2.1),
               (9.0, 3.5, 1.4), (14.0, 12.0, 1.4)]
    f = blob_field(centres, random.Random(21), rough=0.9, cells=8)
    tone = vnoise(random.Random(22), 8)
    for y in range(N):
        for x in range(N):
            on_crack = seg_dist(x + 0.5, y + 0.5, 2.0, 14.5, 13.5, 2.5) < 0.6
            v = f[y][x]
            if v > 0.0:
                l = lit(f, x, y)
                base = [69, 132, 99] if tone[y][x] > 0.45 else [41, 96, 74]
                k = 1.0 + max(-0.25, min(0.3, l * 1.2))
                px[y][x] = shade(base, k)
            elif on_crack:
                px[y][x] = blend(px[y][x], [34, 82, 56], 0.8)
            elif v > -0.3 and tone[y][x] > 0.5:
                px[y][x] = blend(px[y][x], [70, 124, 92], 0.32)
    # Chalcopyrite: one brassy streak on the fracture, the primary ore the
    # green grew out of.
    for x, y in [(5, 9), (6, 9), (10, 6), (11, 5)]:
        px[y][x] = [164, 124, 71]
    return px


def tin(host, rng):
    px = [row[:] for row in host]
    # A quartz vein -- the greisen tin comes in -- milky and straight,
    # pinching out inside the face, with cassiterite crystals in it.
    for y in range(N):
        for x in range(N):
            # An offset at a fracture, rather than one straight white bar.
            d = min(seg_dist(x + 0.5, y + 0.5, 2.5, 2.0, 6.5, 7.5),
                    seg_dist(x + 0.5, y + 0.5, 7.0, 7.5, 13.5, 11.0),
                    seg_dist(x + 0.5, y + 0.5, 9.5, 9.0, 10.5, 13.5)+0.7)
            if d < 1.9:
                k = 1.0 + (rng.random() - 0.5) * 0.08
                px[y][x] = shade([206, 202, 192], k * (0.92 if d > 0.9 else 1.0))
            elif d < 2.6:
                # A dark selvage, so the vein reads in pale limestone too.
                px[y][x] = blend(px[y][x], [84, 80, 76], 0.45)
    # Cassiterite: squat black-brown crystals with a resinous glint on the
    # upper left face, in and beside the vein.
    crystals = [(3, 3, 2), (5, 6, 3), (9, 8, 2), (12, 10, 2)]
    for (cx, cy, s) in crystals:
        for dy in range(s):
            for dx in range(s):
                x, y = (cx + dx) % N, (cy + dy) % N
                if dx == 0 and dy == 0:
                    px[y][x] = [128, 92, 62]
                elif dx + dy >= 2 * (s - 1):
                    px[y][x] = [26, 18, 14]
                else:
                    px[y][x] = [58, 40, 30]
    return px


def iron(host, rng):
    px = [row[:] for row in host]
    # Hematite: red-brown masses with a steel-grey specular face, the host
    # rusted round them, as an iron lode weathers in a wall.
    centres = [(3.0, 5.0, 2.4), (6.0, 3.0, 2.0), (10.5, 9.0, 3.0),
               (8.0, 11.0, 2.2), (3.5, 13.5, 1.4), (14.5, 4.0, 1.2)]
    f = blob_field(centres, random.Random(41), rough=0.9, cells=8)
    tone = vnoise(random.Random(42), 8)
    stain = vnoise(random.Random(43), 4)
    for y in range(N):
        for x in range(N):
            v = f[y][x]
            if v > 0.0:
                l = lit(f, x, y)
                base = [124, 46, 34] if tone[y][x] > 0.5 else [150, 66, 40]
                k = 1.0 + max(-0.22, min(0.22, l * 1.0))
                px[y][x] = shade(base, k)
            elif v > -0.6 and stain[y][x] > 0.42:
                px[y][x] = blend(px[y][x], [164, 92, 50], 0.45)
    # Specularite: steel-grey flakes in two short streaks.
    for (x, y) in [(3, 4), (4, 4), (5, 3), (9, 9), (10, 8), (11, 8)]:
        px[y][x] = [118, 112, 118] if x % 2 else [92, 86, 94]
    return px


DRAW = {'coal': coal, 'copper': copper, 'tin': tin, 'iron': iron}


def host_pixels(path):
    im = load(path)
    p = im.load()
    return [[list(p[x, y][:3]) for x in range(N)] for y in range(N)]


def path_of(ore, host):
    return f'metal/{ore}_ore.png' if host == 'stone' else f'metal/{ore}_ore_{host}.png'


rows = []
for ore in ORES:
    for (host, hp) in HOSTS:
        if host not in FITS[ore]:
            continue
        rng = random.Random(7 + ORES.index(ore))
        im = to_image(DRAW[ore](host_pixels(hp), rng))
        save(im, path_of(ore, host))
    rows.append([path_of(ore, h) for (h, _) in HOSTS if h in FITS[ore]])

# ---- gossan: the rusty cap a lode leaves at the surface ----
def gossan(green):
    rng = random.Random(61)
    base, rel = recolour(load('terrain/cobblestone.png'), [126, 78, 46], cap=1.15)
    limon = patches(rng, 4, 0.62, 1.01)
    holes = patches(random.Random(62), 8, 0.0, 0.16)
    stain = patches(random.Random(63), 4, 0.0, 0.3)
    px = [[None] * N for _ in range(N)]
    for y in range(N):
        for x in range(N):
            c = base[y][x]
            if rel[y][x] < 0.72:
                px[y][x] = shade([74, 42, 26], max(0.6, rel[y][x]))
                continue
            if limon[y][x]:
                c = blend(c, [168, 128, 60], 0.55, rel[y][x])
            if holes[y][x]:
                c = [60, 34, 22]          # boxwork, where the sulphide was
            if green and stain[y][x] and not holes[y][x]:
                c = blend(c, [62, 140, 92], 0.75, rel[y][x])
            px[y][x] = c
    return to_image(px)

save(gossan(False), 'rocks/gossan.png')
save(gossan(True), 'rocks/gossan_green.png')

# ---- malachite float: a green lump lying in the grass ----
def malachite():
    # The stream tin's silhouette (a lump and a chip), lit from the upper
    # left, in malachite's two greens as patches -- the lump is what a
    # copper lode weathers into, and its shape says "pick me up" the way
    # every pebble's does.
    src = load('metal/stream_tin.png')
    p = src.load()
    alpha = [[p[x, y][3] for x in range(N)] for y in range(N)]
    xs = [x for y in range(N) for x in range(N) if alpha[y][x] and x < 12]
    ys = [y for y in range(N) for x in range(N) if alpha[y][x] and x < 12]
    cx, cy = sum(xs) / len(xs), sum(ys) / len(ys)
    tone = vnoise(random.Random(71), 4)
    px = [[None] * N for _ in range(N)]
    for y in range(N):
        for x in range(N):
            if alpha[y][x] == 0:
                continue
            light = 1.0 - 0.09 * (x - cx) - 0.11 * (y - cy)
            # Fractured bands cross the exposed face; the dark host
            # showing at the heel distinguishes this from a loose emerald.
            band = (x + 2*y + int(tone[y][x]*4)) % 9
            c = ([93, 154, 117] if band < 2 else [52, 122, 85] if band < 6 else [39, 87, 66])
            if y > 10 and band > 3:
                c = [84, 74, 59]
            if y + 1 < N and alpha[y + 1][x] == 0:
                light *= 0.75
            px[y][x] = shade(c, max(0.6, min(1.3, light)))
    return to_image(px, alpha)

save(malachite(), 'metal/malachite.png')

def grid(rows, out, scale=6, tile=2):
    """Each picture laid 2x2 (so the seams show), ores down, hosts across."""
    size = N * scale * tile
    g = Image.new('RGBA', (max(len(r) for r in rows) * (size + 8) + 8, len(rows) * (size + 8) + 8), (60, 60, 60, 255))
    for j, r in enumerate(rows):
        for i, p in enumerate(r):
            im = load(p).resize((N * scale, N * scale), Image.NEAREST)
            for ty in range(tile):
                for tx in range(tile):
                    g.alpha_composite(im, (8 + i * (size + 8) + tx * N * scale, 8 + j * (size + 8) + ty * N * scale))
    g.save(out)

if S:
    grid(rows, S + '/lodes.png')
if S:
    sheet(['rocks/gossan.png', 'rocks/gossan_green.png', 'metal/malachite.png', 'metal/stream_tin.png', 'metal/native_copper.png'], S + '/gossan.png', 8)
