"""The garments' pictures: one 64x32 sheet a material, in the skins' layout.

    python tools/textures/draw_garments.py            # writes assets/textures/players/garments/
    python tools/textures/draw_garments.py --sheet X  # ...and a preview of every sheet at 6x to X

"Большую часть одежды сделай текстурой". Every garment was the body's band
re-skinned with one grey picture (`garments.png`) tinted by the garment's
colour, so a wool tunic, a leather tunic and a quilted jacket were the same
cloth in three colours -- and what told them apart was boxes standing off
the body: a belt, a cap's brim and peak, a hood's shell, a boot's toe. Those
boxes read as lumps, and the owner asked for the clothing to be pictures.

**One sheet a material, not one an item, and no tint on any of them**
(`player_model::GARMENT_FILES`). A garment covers the band of the body its
slot covers (`player.bbmodel`'s `<slot> over <part>` cubes): the head's top
three rows and its crown, the torso and the sleeves, the legs to the ankle,
the feet, the hands. Those bands are disjoint on the sheet, so a leather
cap, tunic, leggings and boots are all one leather sheet and each is drawn
where its slot reads; ten sheets carry every garment there is. One sheet an
item was weighed -- thirty pictures each four-fifths empty -- and gave
nothing a material sheet does not.

What the boxes stood for is painted where they stood: the belt across the
tunic's waist row (the row the `BELT` box was on), a wool cap's ribbed
brim and a leather cap's peak on the head band's lowest row, the hood's pale
edge round the face, a boot's toe cap on the front of the foot. The pieces
that still stand off the body -- armour's plates, a cloak's cape, a
snowshoe's frame, the rucksack and its straps -- read the patches at
(52, 0), (52, 11) and (52, 22) of their own garment's sheet
(`player_model::Trim`), so a bronze pauldron is bronze and a fur cape fur.

Rules from `.claude/skills/pixel-textures`: no tints, real pictures;
recolour a finished picture before inventing one (the hide's grain is
`hide/stretched_hide.png`'s, the wool's `hide/wool_block.png`'s); patches,
never lone dots; no waves; highlights capped; a fixed seed so a rerun draws
the same clothes.
"""
import os
import random
import sys

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
from skins import HEAD, TORSO, ARM, LEG, PACK, SIDES, W, H, Sheet, shade, mix, side_shade  # noqa: E402

ROOT = os.path.join(HERE, '..', '..')
OUT = os.path.join(ROOT, 'assets', 'textures', 'players', 'garments')

# Where the standing pieces read (`player_model::{SOFT, PLATE, LATTICE}`).
SOFT = (52, 0)
PLATE = (52, 11)
LATTICE = (52, 22)
PATCH = 10


def lum(c):
    return 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]


def grain_of(path, inset, soften):
    """A finished picture's own light and shade, relative to its mean, as a
    function of the sheet's texel -- tiled, and pulled `soften` of the way to
    flat, because the picture was drawn sixteen texels to a block face and a
    garment's texel is a sixteenth of a body."""
    im = Image.open(os.path.join(ROOT, 'assets', 'textures', path)).convert('RGBA')
    w, h = im.size
    box = im.crop((inset, inset, w - inset, h - inset))
    px = box.load()
    bw, bh = box.size
    vals = [[lum(px[x, y]) for x in range(bw)] for y in range(bh)]
    mean = sum(map(sum, vals)) / (bw * bh)

    def at(x, y):
        r = vals[y % bh][x % bw] / mean
        return 1.0 + (r - 1.0) * (1.0 - soften)
    return at


def patches(rng, spread, cell=2):
    """Soft patches of lighter and darker a `cell` of texels across, never a
    lone speck."""
    memo = {}

    def at(x, y):
        key = (x // cell, y // cell)
        if key not in memo:
            memo[key] = 1.0 + rng.uniform(-spread, spread)
        return memo[key]
    return at


def cap(c, top):
    """Highlights stop at `top` luminance: a pale cloth must not glare."""
    l = lum(c)
    return c if l <= top else shade(c, top / l)


class Garment(Sheet):
    """A sheet whose every texel starts as the material, so a face of any
    band of any slot lands on paint (`every_face_of_the_model_lands_on_a_
    painted_part_of_its_picture`) -- and then gets the garments drawn on
    the bands they cover."""

    def __init__(self, surface):
        super().__init__()
        self.surface = surface
        for name, faces in (('head', HEAD), ('torso', TORSO), ('arm', ARM), ('leg', LEG), ('pack', PACK)):
            for face, (x, y, w, h) in faces.items():
                for j in range(h):
                    for i in range(w):
                        c = surface(x + i, y + j)
                        if face in SIDES:
                            c = side_shade(c, face)
                        self.put(x + i, y + j, c)
        for (x, y) in (SOFT, PLATE, LATTICE):
            self.rect(x, y, PATCH, PATCH, lambda i, j, x=x, y=y: surface(x + i, y + j))

    def at(self, x, y):
        return self.px[x, y][:3]

    def sides(self, faces, rows, paint, which=SIDES):
        """`paint(c, i, j, face, w)` over the rows `rows` of the four sides
        of a box, `c` the material already there."""
        for face in which:
            x, y, w, h = faces[face]
            for j in rows:
                if j >= h:
                    continue
                for i in range(w):
                    c = paint(self.at(x + i, y + j), i, j, face, w)
                    if c is not None:
                        self.put(x + i, y + j, c)

    def face(self, faces, name, paint):
        x, y, w, h = faces[name]
        for j in range(h):
            for i in range(w):
                c = paint(self.at(x + i, y + j), i, j, w, h)
                if c is not None:
                    self.put(x + i, y + j, c)

    def patch(self, where, paint):
        x, y = where
        for j in range(PATCH):
            for i in range(PATCH):
                self.put(x + i, y + j, paint(self.at(x + i, y + j), i, j))


def toward_front(face, i, w):
    """Whether column `i` of a side face is the one beside the front: the
    right side's last column and the left side's first, as the net folds."""
    return (face == 'right' and i == w - 1) or (face == 'left' and i == 0)


def outer_seam(face, i, w):
    """The column a limb's outer seam runs down: the side's middle-back."""
    return face in ('right', 'left') and i == (1 if face == 'right' else w - 2)


# ---- the parts every cloth garment shares ----

def belt(g, strap, buckle):
    """A belt across the waist -- the torso's seventh row, where the `BELT`
    box stood -- with its buckle on the front's middle two texels and the
    strap's tail a texel down beside it."""
    g.sides(TORSO, [6], lambda c, i, j, f, w: side_shade(strap, f))
    x, y, w, h = TORSO['front']
    g.put(x + 2, y + 6, buckle)
    g.put(x + 3, y + 6, shade(buckle, 0.86))
    g.put(x + 2, y + 7, shade(strap, 0.9))


def hem(g, faces, row, k):
    g.sides(faces, [row], lambda c, i, j, f, w: shade(c, k))


def stitched_seams(g, faces, rows, thread):
    """A seam down each side face's outer column: the seam a shade darker,
    and the thread over it in dashes of two rows, so it reads as stitching
    and not as a row of dots."""
    def paint(c, i, j, f, w):
        if outer_seam(f, i, w):
            return side_shade(thread, f) if j % 4 in (1, 2) else shade(c, 0.82)
        return None
    g.sides(faces, rows, paint)


# ---- the materials ----

def leather_sheet():
    rng = random.Random(201)
    grain = grain_of('hide/stretched_hide.png', 2, 0.55)
    mottle = patches(rng, 0.04)
    mid = (116, 80, 50)
    g = Garment(lambda x, y: shade(mid, grain(x, y) * mottle(x, y)))
    dark = shade(mid, 0.6)
    thread = (150, 122, 86)
    # The cap: four panels sewn at the crown, a stitched rim -- and the peak
    # over the eyes (the `PEAK` box), a stiff tongue of darker hide on the
    # front's lowest band row with its lit top edge above it.
    g.face(HEAD, 'top', lambda c, i, j, w, h: shade(c, 0.8) if i == 3 or j == 3 else None)
    g.sides(HEAD, [2], lambda c, i, j, f, w: side_shade(thread, f) if i % 3 == 1 else shade(c, 0.74))
    x, y, _, _ = HEAD['front']
    for i in range(1, 6):
        g.put(x + i, y + 1, shade(mid, 1.08))
        g.put(x + i, y + 2, shade(mid, 0.56))
    # The tunic: a collar, laces crossing down the chest, seams down the
    # sides, a hem, the belt -- and sleeves to the elbow with a turned cuff.
    hem(g, TORSO, 0, 0.78)
    hem(g, TORSO, 8, 0.74)
    stitched_seams(g, TORSO, range(1, 8), thread)
    x, y, _, _ = TORSO['front']
    for j in range(1, 5):
        g.put(x + 2 + (j % 2), y + j, dark)
    belt(g, (64, 42, 26), (176, 150, 104))
    hem(g, ARM, 4, 0.74)
    stitched_seams(g, ARM, range(0, 4), thread)
    # The leggings: the outer seam stitched, a darker patch worn at the knee,
    # the hem at the ankle.
    stitched_seams(g, LEG, range(0, 8), thread)
    x, y, _, _ = LEG['front']
    for j in (5, 6):
        for i in (0, 1, 2):
            g.put(x + i, y + j, shade(g.at(x + i, y + j), 0.88))
    hem(g, LEG, 8, 0.74)
    boots(g, 0.82, toe=shade(mid, 1.06), sole=(46, 32, 22), cuff=shade(mid, 0.66))
    # The rucksack: a hide sack on a stick frame, the flap tied down -- its
    # own pale hide, not the tunic's tan, with the frame's poles down the
    # back's edges.
    sack = (146, 106, 70)
    pole = (104, 82, 56)
    for face in SIDES:
        x, y, w, h = PACK[face]
        for j in range(h):
            for i in range(w):
                c = side_shade(shade(sack, grain(x + i, y + j) * mottle(x + i, y + j)), face)
                if j in (0, 2):
                    c = side_shade(shade(sack, 0.7), face)
                if face in ('back', 'front') and i in (0, w - 1):
                    c = side_shade(pole, face)
                g.put(x + i, y + j, c)
    x, y, w, h = PACK['back']
    g.put(x + 2, y + 3, (70, 48, 30))
    g.put(x + 3, y + 3, (70, 48, 30))
    for face in ('top', 'bottom'):
        x, y, w, h = PACK[face]
        g.rect(x, y, w, h, lambda i, j: pole if i in (0, w - 1) else shade(sack, 0.82))
    # The straps' patch (`STRAPS`): a thong of the tunic's leather with its
    # edge darker.
    g.patch(SOFT, lambda c, i, j: shade(c, 0.72) if j == 0 else shade(c, 0.9))
    return g


def boots(g, k, toe, sole, cuff, laces=None):
    """The feet's band: the three lowest rows of the leg. A turned cuff on
    the top row, the sole on the lowest, and the toe cap (the `TOE` box) on
    the front of the middle row and the columns of the sides beside it. `k`
    darkens the material for the boot's body: a boot is the hide doubled."""
    def paint(c, i, j, f, w):
        if j == 9:
            return side_shade(cuff, f)
        if j == 11:
            return side_shade(sole, f)
        if f == 'front' or toward_front(f, i, w):
            return side_shade(toe, f) if f != 'front' else toe
        return shade(c, k)
    g.sides(LEG, [9, 10, 11], paint)
    if laces:
        x, y, _, _ = LEG['front']
        g.put(x + 1, y + 9, laces)
    x, y, w, h = LEG['bottom']
    g.rect(x, y, w, h, shade(sole, 0.9))


def wool_sheet():
    rng = random.Random(202)
    grain = grain_of('hide/wool_block.png', 1, 0.6)
    mottle = patches(rng, 0.03)
    mid = (184, 176, 158)

    def knit(x, y):
        # Rows of stitches: every other row a step down, and the stitches of
        # a row in pairs, staggered row to row -- the knit's own texture,
        # straight, never a wave.
        row = 0.95 if y % 2 else 1.0
        stitch = 0.97 if ((x + (y % 2)) // 2) % 2 else 1.0
        return cap(shade(mid, grain(x, y) * mottle(x, y) * row * stitch), 172)
    g = Garment(knit)

    def rib(c, i, j, f, w):
        return side_shade(shade(mid, 0.84 if i % 2 else 0.98), f)
    # The cap's rolled brim (the `BRIM` box): its lowest row ribbed and a
    # shade down, the row over it in the roll's shadow.
    g.sides(HEAD, [2], rib)
    g.sides(HEAD, [1], lambda c, i, j, f, w: shade(c, 0.9))
    # The tunic: a ribbed collar, cuffs and hem, and a thong belt.
    g.sides(TORSO, [0, 8], rib)
    g.sides(ARM, [4], rib)
    belt(g, (96, 66, 42), (150, 120, 82))
    # The leggings, ribbed at the ankle.
    g.sides(LEG, [8], rib)
    # Felted boots on a leather sole, the toe a leather cap.
    boots(g, 0.78, toe=(120, 84, 54), sole=(70, 50, 34), cuff=shade(mid, 0.9))
    # The cloak's patch (`CLOAK`): the same wool woven rather than knitted,
    # its edge a darker hem.
    weave = patches(rng, 0.04, 2)
    g.patch(SOFT, lambda c, i, j: cap(shade(mid, (0.8 if j == 0 else 1.0) * weave(i, j) * (0.96 if j % 2 else 1.0)), 172))
    return g


def cloth_sheet():
    rng = random.Random(203)
    mottle = patches(rng, 0.035)
    mid = (164, 152, 124)

    def linen(x, y):
        # A plain weave: two-texel dashes a step lighter and darker, row on
        # row, offset -- a cloth's grain and not a checkerboard.
        weave = 1.02 if ((x + 2 * (y % 2)) // 2) % 2 else 0.97
        return shade(mid, weave * mottle(x, y))
    g = Garment(linen)
    # The cap: a folded hem on the band's lowest row, seams at the crown.
    hem(g, HEAD, 2, 0.8)
    g.face(HEAD, 'top', lambda c, i, j, w, h: shade(c, 0.86) if i == 3 else None)
    # The tunic: a neck slit in the front's middle, a hem, a madder sash.
    hem(g, TORSO, 0, 0.82)
    hem(g, TORSO, 8, 0.8)
    x, y, _, _ = TORSO['front']
    for j in (0, 1, 2):
        g.put(x + 3, y + j, shade(mid, 0.6))
    belt(g, (132, 68, 46), (150, 84, 58))
    hem(g, ARM, 4, 0.82)
    # The trousers: an outer seam and a hem.
    g.sides(LEG, range(0, 8), lambda c, i, j, f, w: shade(c, 0.85) if outer_seam(f, i, w) else None)
    hem(g, LEG, 8, 0.8)
    # Wraps: strips wound round the foot, each a row, the strip's edge
    # stepping a texel along on every turn.
    def wrap(c, i, j, f, w):
        if j == 11:
            return side_shade(shade(mid, 0.6), f)
        k = 0.92 if j == 10 else 1.0
        edge = (i + j) % 4 == 0
        return side_shade(shade(mid, k * (0.78 if edge else 1.0)), f)
    g.sides(LEG, [9, 10, 11], wrap)
    x, y, w, h = LEG['bottom']
    g.rect(x, y, w, h, shade(mid, 0.55))
    return g


def fur_sheet():
    rng = random.Random(204)
    mid = (96, 78, 62)
    tufts = {}

    def fur(x, y):
        # Tufts: a column's hair in runs of two rows lighter or darker, the
        # runs staggered column to column -- the lie of a pelt, straight
        # down.
        key = (x, (y + (x % 2)) // 2)
        if key not in tufts:
            tufts[key] = rng.choice((0.84, 0.94, 1.0, 1.06, 1.14))
        return shade(mid, tufts[key])
    g = Garment(fur)
    ruff = (164, 144, 114)
    # The hood: fur over the crown, and its pale edge round the face (the
    # `HOOD` shell's rim) -- the front's lowest band row and the side
    # columns beside the face, ragged.
    x, y, w, _ = HEAD['front']
    for i in range(w):
        g.put(x + i, y + 2, shade(ruff, 0.92 if i % 2 else 1.0))
    g.sides(HEAD, [0, 1, 2], lambda c, i, j, f, w: side_shade(shade(ruff, 0.94 if j % 2 else 1.0), f)
            if toward_front(f, i, w) else None, which=('right', 'left'))
    # The mittens (`Slot::Hands`): the hand's two rows, a ruff for a cuff and
    # the palm a sewn hide, darker.
    g.sides(ARM, [8], lambda c, i, j, f, w: side_shade(shade(ruff, 0.92 if i % 2 else 1.0), f))
    g.sides(ARM, [9], lambda c, i, j, f, w: shade(c, 0.9))
    x, y, w, h = ARM['bottom']
    g.rect(x, y, w, h, (74, 54, 38))
    # The cloak's patch: fur, its top row the shoulders' darker seam.
    g.patch(SOFT, lambda c, i, j: shade(c, 0.78) if j == 0 else c)
    return g


def metal_sheet(mid, seed, top):
    rng = random.Random(seed)
    hammer = patches(rng, 0.03)

    def plate(x, y):
        return cap(shade(mid, hammer(x, y)), top)
    g = Garment(plate)
    rim = cap(shade(mid, 1.16), top)
    seam = shade(mid, 0.66)
    # The helm's band, which shows under the shell (`HELM`) only at the
    # brow: a plate over the forehead and the shell's rolled rim under it.
    g.sides(HEAD, [2], lambda c, i, j, f, w: side_shade(rim, f))
    g.face(HEAD, 'top', lambda c, i, j, w, h: rim if i == 3 else (seam if i in (2, 4) and j % 3 == 0 else None))
    # The cuirass: a breastplate with a ridge down its middle and a rolled
    # rim at the neck, the side plates' joins down the sides, and the
    # lames under the girdle (`GIRDLE`, which stands off the sixth row).
    g.sides(TORSO, [0], lambda c, i, j, f, w: side_shade(rim, f))
    x, y, w, h = TORSO['front']
    for j in range(1, 6):
        g.put(x + 2, y + j, rim)
        g.put(x + 3, y + j, shade(mid, 0.86))
    g.sides(TORSO, range(1, 9), lambda c, i, j, f, w: side_shade(seam, f) if f in ('right', 'left') and i == 0 else None)
    g.sides(TORSO, [6], lambda c, i, j, f, w: side_shade(seam, f))
    g.sides(TORSO, [7], lambda c, i, j, f, w: side_shade(rim, f))
    # Rivets: a pair a plate, on the lame's lit edge, darker -- never on the
    # helm's shell, where a row of them read as a second pair of eyes.
    for face in ('front', 'back'):
        x, y, w, h = TORSO[face]
        for i in (0, w - 1):
            g.put(x + i, y + 8, side_shade(seam, face))
    # Greaves: the shin's plate over the legs band's three shin rows, a lit
    # rim at its top, a ridge down the front, and the strap behind.
    g.sides(LEG, [6], lambda c, i, j, f, w: side_shade(rim, f))
    x, y, _, _ = LEG['front']
    g.put(x + 1, y + 7, rim)
    g.put(x + 1, y + 8, rim)
    g.sides(LEG, [7], lambda c, i, j, f, w: (60, 42, 28) if f == 'back' else None, which=('back',))
    # Boots of plate: lames with a lit edge, the toe plate lit, a leather
    # sole (the `SABATON` stands off the toe).
    def sabaton(c, i, j, f, w):
        if j == 11:
            return side_shade((52, 38, 26), f)
        if j == 9:
            return side_shade(rim, f)
        if f == 'front' or toward_front(f, i, w):
            return side_shade(cap(shade(mid, 1.08), top), f)
        return None
    g.sides(LEG, [9, 10, 11], sabaton)
    x, y, w, h = LEG['bottom']
    g.rect(x, y, w, h, (52, 38, 26))
    # The standing pieces' patch: a bright rim along the first row (the
    # edge that catches the light), the rolled edge's shadow under it,
    # hammered plate below.
    g.patch(PLATE, lambda c, i, j: rim if j == 0 else (shade(c, 0.84) if j == 1 else c))
    return g


def quilted_sheet():
    rng = random.Random(207)
    mottle = patches(rng, 0.03)
    mid = (158, 142, 112)

    def quilt(x, y):
        # The quilting: a stitched line every third texel both ways, the
        # padding between them puffed up a step.
        if x % 3 == 0 or y % 3 == 0:
            return shade(mid, 0.8 * mottle(x, y))
        return shade(mid, 1.04 * mottle(x, y))
    g = Garment(quilt)
    hem(g, TORSO, 0, 0.72)
    hem(g, TORSO, 8, 0.72)
    hem(g, ARM, 4, 0.74)
    belt(g, (70, 48, 30), (168, 140, 96))
    return g


def tarred_sheet():
    rng = random.Random(208)
    mid = (60, 46, 36)
    streaks = {}

    def tar(x, y):
        # Pitch on cloth: dark, with the shine running down it in straight
        # streaks three rows long where the tar lies thick.
        key = (x, y // 3)
        if key not in streaks:
            streaks[key] = rng.choice((0.92, 1.0, 1.0, 1.0, 1.3))
        return shade(mid, streaks[key])
    g = Garment(tar)
    hem(g, TORSO, 0, 0.8)
    # A worn hem, where the tar has rubbed off the cloth under it.
    g.sides(TORSO, [8], lambda c, i, j, f, w: side_shade((92, 74, 56) if i % 2 else (78, 62, 48), f))
    g.sides(ARM, [4], lambda c, i, j, f, w: side_shade((86, 70, 52), f))
    # A rope belt, the one pale thing on the coat.
    belt(g, (128, 106, 70), (104, 86, 56))
    return g


def rawhide_sheet():
    rng = random.Random(209)
    grain = grain_of('hide/stretched_hide.png', 2, 0.6)
    mottle = patches(rng, 0.04)
    mid = (168, 134, 92)
    g = Garment(lambda x, y: cap(shade(mid, grain(x, y) * mottle(x, y)), 150))
    thong = (92, 64, 40)
    # Rawhide shoes: the hide gathered round the ankle on a thong, puckered
    # over the toe in pleats, the sole the hide doubled and darker.
    def shoe(c, i, j, f, w):
        if j == 9:
            return side_shade(thong, f)
        if j == 11:
            return side_shade(shade(mid, 0.62), f)
        if f == 'front':
            return shade(c, 0.8 if i == 1 else 1.04)
        return None
    g.sides(LEG, [9, 10, 11], shoe)
    x, y, w, h = LEG['bottom']
    g.rect(x, y, w, h, shade(mid, 0.55))
    # The snowshoe's lattice (`SNOWSHOE`): a bent ash frame along the first
    # row and column, rawhide lacing across the rest, the gaps between the
    # cords dark.
    ash = (184, 160, 118)
    cord = (138, 108, 74)
    gap = (62, 52, 42)
    g.patch(LATTICE, lambda c, i, j: ash if i == 0 or j == 0 else (cord if i % 2 == 0 or j % 2 == 0 else gap))
    return g


def straw_sheet():
    rng = random.Random(210)
    mid = (168, 156, 96)
    strands = {}

    def straw(x, y):
        # Strands of dry grass hanging straight, each a column a few rows
        # long in its own shade of straw -- some greener, some bleached.
        key = (x, (y + 3 * (x % 3)) // 4)
        if key not in strands:
            strands[key] = rng.choice(((0.86, 0.0), (0.96, 0.0), (1.04, 0.0), (1.0, 0.25), (0.9, 0.15)))
        k, green = strands[key]
        return cap(mix(shade(mid, k), (120, 132, 70), green), 160)
    g = Garment(straw)
    # The cape's patch: the strands, and the cord they are tied on.
    g.patch(SOFT, lambda c, i, j: (104, 84, 52) if j == 0 else c)
    return g


SHEETS = [
    ('leather', leather_sheet),
    ('wool', wool_sheet),
    ('cloth', cloth_sheet),
    ('fur', fur_sheet),
    ('bronze', lambda: metal_sheet((178, 134, 62), 205, 166)),
    ('iron', lambda: metal_sheet((134, 136, 140), 206, 160)),
    ('quilted', quilted_sheet),
    ('tarred', tarred_sheet),
    ('rawhide', rawhide_sheet),
    ('straw', straw_sheet),
]


def main():
    out = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else OUT
    os.makedirs(out, exist_ok=True)
    pictures = []
    for name, draw in SHEETS:
        im = draw().im
        im.save(os.path.join(out, f'{name}.png'), optimize=True)
        pictures.append(im)
    if '--sheet' in sys.argv:
        path = sys.argv[sys.argv.index('--sheet') + 1]
        scale = 6
        cols = 2
        rows = (len(pictures) + cols - 1) // cols
        sheet = Image.new('RGBA', ((W * scale + 8) * cols, (H * scale + 8) * rows), (50, 50, 50, 255))
        for i, im in enumerate(pictures):
            big = im.resize((W * scale, H * scale), Image.NEAREST)
            sheet.alpha_composite(big, ((i % cols) * (W * scale + 8) + 4, (i // cols) * (H * scale + 8) + 4))
        sheet.save(path)


if __name__ == '__main__':
    main()
