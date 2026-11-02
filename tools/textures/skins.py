"""The player skins and the garments' picture, drawn in code.

    python tools/textures/skins.py            # writes assets/textures/players/
    python tools/textures/skins.py --sheet X  # ...and a preview of every net at 8x to X
    python tools/textures/skins.py --out D    # writes the pictures to D instead

Every skin is the same 64x32 layout, one texel to a sixteenth of a block
(`player_model::PARTS`, `net`): the head's net at (0, 0), the torso's at
(0, 16), an arm's at (20, 16) and a leg's at (34, 16), each the classic
unfolded box -- the four sides in a strip under the top and the bottom.
The garments' picture is the same layout in grey, worn over the band of the
body a garment covers and tinted with its colour, with the rucksack's net at
(32, 0).

The people are stone-age people: hide, woven grass and bark cloth, fur,
ochre and woad, and hair cut with a flint. Eight of them, told apart across
a clearing by skin, hair and clothes, not by a tint.

Rules from `.claude/skills/pixel-textures`: patches, never lone dots; no
waves; highlights capped; a fixed seed so a rerun draws the same people.
"""
import sys, random, os
from PIL import Image

OUT = os.path.join(os.path.dirname(__file__), '..', '..', 'assets', 'textures', 'players')
W, H = 64, 32


def clamp(v):
    return int(max(0, min(255, round(v))))


def shade(c, k):
    return tuple(clamp(x * k) for x in c[:3])


def mix(a, b, t):
    return tuple(clamp(a[i] * (1 - t) + b[i] * t) for i in range(3))


class Sheet:
    def __init__(self):
        self.im = Image.new('RGBA', (W, H), (0, 0, 0, 0))
        self.px = self.im.load()

    def put(self, x, y, c):
        if 0 <= x < W and 0 <= y < H:
            self.px[x, y] = tuple(c[:3]) + (255,)

    def rect(self, x, y, w, h, colour):
        for j in range(h):
            for i in range(w):
                c = colour(i, j) if callable(colour) else colour
                self.put(x + i, y + j, c)


def box_faces(sheet_xy, size):
    """The six faces of a box's net: name -> (x, y, w, h), in `net`'s order."""
    x, y = sheet_xy
    w, h, d = size
    return {
        'top': (x + d, y, w, d),
        'bottom': (x + d + w, y, w, d),
        'right': (x, y + d, d, h),
        'left': (x + d + w, y + d, d, h),
        'back': (x + d + w + d, y + d, w, h),
        'front': (x + d, y + d, w, h),
    }


# Seven across, tall and deep: a texel off each side of the eight it was
# ("чуть-чуть уменьши голову"). An odd width gives the face a middle column,
# which is where the nose is.
HEAD = box_faces((0, 0), (7, 7, 7))
TORSO = box_faces((0, 16), (6, 9, 4))
ARM = box_faces((20, 16), (3, 10, 4))
LEG = box_faces((34, 16), (3, 12, 4))
PACK = box_faces((32, 0), (6, 7, 3))
SIDES = ('right', 'front', 'left', 'back')


def grain(rng, colour, spread=0.07, cells=None):
    """A material: its colour, with soft patches of lighter and darker --
    rows of two or three texels, never a lone speck."""
    memo = {}

    def at(i, j):
        key = (i // 2, j // 2)
        if key not in memo:
            memo[key] = 1.0 + rng.uniform(-spread, spread)
        return shade(colour, memo[key])
    return at


def paint_sides(s, faces, rows, rng):
    """Bands down the four sides of a box: `rows` is a list of
    (height, colour-or-function) from the top."""
    for name in SIDES:
        x, y, w, h = faces[name]
        top = 0
        for height, colour in rows:
            for j in range(height):
                for i in range(w):
                    c = colour(i, top + j, name) if callable(colour) else colour
                    s.put(x + i, y + top + j, c)
            top += height


def side_shade(c, name):
    # A little darker down the back and the sides than the front, so a
    # figure in one colour still has a front.
    return shade(c, {'front': 1.0, 'right': 0.92, 'left': 0.92, 'back': 0.86}[name])


def person(p, seed):
    rng = random.Random(seed)
    s = Sheet()
    skin, hair = p['skin'], p['hair']
    skin_d = shade(skin, 0.86)
    hair_d = shade(hair, 0.78)

    # ---- the head ----
    # The crown: hair, or the bare scalp of a shaved head; the underside: the
    # chin and neck.
    x, y, w, h = HEAD['top']
    s.rect(x, y, w, h, grain(rng, hair if p['hair_style'] != 'shaved' else skin_d, 0.08))
    x, y, w, h = HEAD['bottom']
    s.rect(x, y, w, h, skin_d)
    fringe = {'short': 2, 'long': 2, 'curly': 3, 'braids': 2, 'band': 2, 'shaved': 0, 'elder': 2, 'tied': 2}[p['hair_style']]
    for name in SIDES:
        x, y, w, h = HEAD[name]
        hair_rows = {'front': fringe, 'back': 7 if p['hair_style'] in ('long', 'braids', 'elder') else 4,
                     'right': 6 if p['hair_style'] in ('long', 'braids', 'elder') else 4,
                     'left': 6 if p['hair_style'] in ('long', 'braids', 'elder') else 4}[name]
        if p['hair_style'] == 'shaved':
            hair_rows = 0
        hair_paint = grain(rng, hair, 0.08)
        for j in range(h):
            for i in range(w):
                c = side_shade(skin, name)
                if j < hair_rows:
                    c = side_shade(hair_paint(i, j), name)
                    # Sides: the hair runs back from the temple, so the
                    # front column of a side face is skin below the fringe.
                    if name == 'right' and i >= w - 2 and j >= fringe:
                        c = side_shade(skin, name)
                    if name == 'left' and i <= 1 and j >= fringe:
                        c = side_shade(skin, name)
                s.put(x + i, y + j, c)
        if name in ('right', 'left') and hair_rows:
            # An ear, a shade darker than the cheek.
            ex = x + 3
            s.put(ex, y + 3, shade(skin, 0.8))
            s.put(ex, y + 4, shade(skin, 0.8))
    if p['hair_style'] == 'curly':
        # Curls: the fringe's edge broken into pairs.
        x, y, _, _ = HEAD['front']
        for i in (0, 6):
            s.put(x + i, y + 3, hair_d)
    if p['hair_style'] == 'band':
        # A headband of hide across the brow and round the head.
        for name in SIDES:
            x, y, w, _ = HEAD[name]
            for i in range(w):
                s.put(x + i, y + 1, p['band'])
    if p['hair_style'] == 'braids':
        # Two braids down the back, a darker plait in each.
        x, y, _, _ = HEAD['back']
        for j in range(7):
            for i in (2, 4):
                s.put(x + i, y + j, hair_d if j % 2 else hair)
    if p['hair_style'] == 'tied':
        x, y, _, _ = HEAD['back']
        for j in (2, 3):
            s.put(x + 3, y + j, p['band'])

    # The face, as seen from in front: the figure's right on the left. Seven
    # texels by seven, so every texel is a feature and none is decoration.
    # Rows: 0..1 the fringe, 2 the brows, 3 the eyes, 4 the cheekbones and
    # the nose's shadow, 5 the mouth, 6 the chin.
    #
    # **Everything is the skin's own colour, lit or shaded** -- the cheeks a
    # step lighter, the nose's underside and the mouth darker, the jaw's
    # edge a little -- so one rule draws all eight people, and a face on
    # dark skin reads exactly as one on fair skin does. The face that was
    # here before had the same features flat on a flat ground: eyes, a
    # mouth, and nothing to say the head in front of them was round, so from
    # a few paces it was a mask, and the nose -- a texel a shade darker in
    # the middle of the eye row -- read as a third eye between the two.
    x, y, _, _ = HEAD['front']
    lit = lambda k: tuple(clamp(c * k) for c in skin)
    warm = lambda c, t: mix(c, (210, 96, 76), t)
    for j in range(fringe, 7):
        for i in range(7):
            # The front's edge columns turn away from the light: a texel of
            # shade down each side gives the head its roundness.
            if p['hair_style'] == 'curly' and j == 3 and i in (0, 6):
                continue  # the curls the fringe's edge broke into, above
            s.put(x + i, y + j, lit(0.95) if i in (0, 6) else skin)
    # The brows: a bar over each eye in the hair's own dark, the outer end
    # a step lighter so the brow tapers rather than ending in a block; the
    # bridge between them lit, as the brow ridge is.
    brow = hair_d if p['hair_style'] != 'shaved' else shade(skin, 0.66)
    brow_end = mix(brow, skin, 0.4)
    if fringe <= 2:
        for i, c in ((1, brow_end), (2, brow), (4, brow), (5, brow_end)):
            s.put(x + i, y + 2, c)
        s.put(x + 3, y + 2, lit(1.05))
    # The eyes: the white outside, the iris inside -- a pair looking out of
    # the face, not at each other -- the iris darkened towards a pupil so it
    # holds against any skin.
    #
    # **The white stands a fixed step above its own skin, not at one
    # white for everybody.** One near-white on every face was a quiet
    # texel on fair skin and a lamp on dark skin: the eye read twice its
    # size and the face stared ("на тёмной коже глаза слишком большие").
    # A warm light grey a set distance lighter than the cheek gives every
    # face the same eye; on fair skin that is nearly white, on the darkest
    # a warm grey.
    def lum(c):
        return 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
    sclera = (214, 206, 190)
    white = shade(sclera, min(1.0, (lum(skin) + 62) / lum(sclera)))
    iris = shade(p['eyes'], 0.8)
    s.put(x + 1, y + 3, white)
    s.put(x + 2, y + 3, iris)
    s.put(x + 4, y + 3, iris)
    s.put(x + 5, y + 3, white)
    # The nose: its bridge between the eyes lit, its underside in shadow,
    # lighter than the mouth under it so the two do not join. Only the one
    # texel of shadow: wings shaded either side of it as well
    # made the middle of the face a smudge three texels wide.
    s.put(x + 3, y + 3, lit(1.06))
    s.put(x + 3, y + 4, lit(0.85))
    # The cheekbones, in the light, a little warm.
    s.put(x + 1, y + 4, warm(lit(1.05), 0.05))
    s.put(x + 5, y + 4, warm(lit(1.05), 0.05))
    # The mouth: one line where the lips part, its corners a shade lighter
    # than its middle, in the skin's own dark and not a red. A red mouth
    # with corners much lighter, under a dark nose, was a snout from a
    # pace off -- the render said so where the net at 8x did not.
    mouth = p.get('mouth', warm(lit(0.6), 0.06))
    s.put(x + 2, y + 5, mix(mouth, skin, 0.1))
    s.put(x + 3, y + 5, mouth)
    s.put(x + 4, y + 5, mix(mouth, skin, 0.1))
    # The chin, lit under the lip.
    s.put(x + 3, y + 6, lit(1.04))
    if p.get('beard'):
        for j in (4, 5, 6):
            for i in range(7):
                if j == 4 and i in (1, 2, 3, 4, 5):
                    continue
                if j == 5 and i in (2, 3, 4):
                    continue
                s.put(x + i, y + j, p['beard'])
        for name in ('right', 'left'):
            fx, fy, _, _ = HEAD[name]
            for j in (5, 6):
                for i in ((4, 5, 6) if name == 'right' else (0, 1, 2)):
                    s.put(fx + i, fy + j, side_shade(p['beard'], name))
    if p.get('paint'):
        # Face paint: a bar across the shaved brow and a stripe down each
        # cheek's edge. It was two bars right under the eyes and one under
        # the mouth: pale texels touching the whites made the eyes two
        # texels tall, and the one under the lip was a tooth ("торчат
        # зубы"). Paint stays off every texel beside an eye or the mouth.
        for i in (2, 3, 4):
            s.put(x + i, y + 1, p['paint'])
        for j in (4, 5):
            s.put(x + 0, y + j, p['paint'])
            s.put(x + 6, y + j, p['paint'])

    # ---- the torso ----
    top = p['top']
    body = grain(rng, top['colour'], 0.06)
    for name in SIDES:
        x, y, w, h = TORSO[name]
        for j in range(h):
            for i in range(w):
                c = side_shade(body(i, j), name)
                if top.get('bare_chest') and name == 'front' and j < top['bare_chest']:
                    c = side_shade(skin, name)
                if top.get('neck') and name == 'front' and j == 0 and i in (2, 3):
                    c = skin
                if top.get('belt') is not None and j == top['belt']:
                    c = side_shade(p['belt_colour'], name)
                if top.get('hem') and j == h - 1:
                    c = side_shade(shade(top['colour'], 0.75), name)
                s.put(x + i, y + j, c)
    x, y, w, h = TORSO['top']
    s.rect(x, y, w, h, top['colour'] if not top.get('bare_chest') else skin)
    if top.get('neck'):
        s.put(x + 2, y + 0, skin)
        s.put(x + 3, y + 0, skin)
    x, y, w, h = TORSO['bottom']
    s.rect(x, y, w, h, shade(p['legs']['colour'], 0.8))
    fx, fy, _, _ = TORSO['front']
    if top.get('laces'):
        # Lacing down the chest: two thongs crossing.
        for j in range(1, 6, 2):
            s.put(fx + 2, fy + j, top['laces'])
            s.put(fx + 3, fy + j + 1, top['laces'])
    if top.get('beads'):
        # A string of beads hanging in a V on the chest, none on the
        # torso's top row: a pale bead there sits right under the chin, and
        # from in front the row of them was a row of teeth.
        b = top['beads']
        s.put(fx + 1, fy + 1, b[1])
        s.put(fx + 4, fy + 1, b[2])
        s.put(fx + 2, fy + 2, b[0])
        s.put(fx + 3, fy + 2, b[1])
    if top.get('fur_edge'):
        # A fur collar and a ragged hem.
        for name in SIDES:
            x, y, w, h = TORSO[name]
            for i in range(w):
                s.put(x + i, y + 0, side_shade(top['fur_edge'], name))
                if i % 2 == 0:
                    s.put(x + i, y + h - 1, side_shade(shade(top['fur_edge'], 0.85), name))
    if top.get('spots'):
        # A spotted pelt: patches of two, never one.
        for name in SIDES:
            x, y, w, h = TORSO[name]
            for (i, j) in ((0, 1), (3, 2), (1, 5), (4, 6), (2, 8)):
                if i < w - 1 and j < h:
                    s.put(x + i, y + j, side_shade(top['spots'], name))
                    s.put(x + i + 1, y + j, side_shade(top['spots'], name))
    if top.get('fringe'):
        for name in SIDES:
            x, y, w, h = TORSO[name]
            for i in range(w):
                if i % 2:
                    s.put(x + i, y + h - 1, side_shade(shade(top['colour'], 0.7), name))

    # ---- the arms ----
    sleeve = top.get('sleeve', 0)
    arm_cloth = grain(rng, top['colour'], 0.06)
    for name in SIDES:
        x, y, w, h = ARM[name]
        for j in range(h):
            for i in range(w):
                if j < sleeve:
                    c = side_shade(arm_cloth(i, j), name)
                elif j >= h - 2:
                    # The hand: a shade darker at the knuckles' row.
                    c = side_shade(shade(skin, 0.95 if j == h - 2 else 0.88), name)
                else:
                    c = side_shade(skin, name)
                if top.get('cuff') and j == sleeve - 1 and sleeve:
                    c = side_shade(shade(top['colour'], 0.72), name)
                if p.get('armband') and j == 5:
                    c = side_shade(p['armband'], name)
                s.put(x + i, y + j, c)
    x, y, w, h = ARM['top']
    s.rect(x, y, w, h, top['colour'] if sleeve else skin)
    x, y, w, h = ARM['bottom']
    s.rect(x, y, w, h, skin_d)

    # ---- the legs ----
    legs = p['legs']
    cloth = grain(rng, legs['colour'], 0.06)
    feet = p['feet']
    for name in SIDES:
        x, y, w, h = LEG[name]
        for j in range(h):
            for i in range(w):
                if j < legs['rows']:
                    c = side_shade(cloth(i, j), name)
                elif j >= h - feet['rows']:
                    c = side_shade(feet['colour'], name)
                    if feet.get('wraps') and (j - (h - feet['rows'])) % 2 == 1:
                        c = side_shade(shade(feet['colour'], 0.82), name)
                else:
                    c = side_shade(skin, name)
                    if legs.get('wraps') and j % 2 == 0:
                        c = side_shade(legs['wraps'], name)
                if j == legs['rows'] - 1 and legs.get('hem'):
                    c = side_shade(shade(legs['colour'], 0.75), name)
                s.put(x + i, y + j, c)
    x, y, w, h = LEG['top']
    s.rect(x, y, w, h, legs['colour'])
    x, y, w, h = LEG['bottom']
    s.rect(x, y, w, h, shade(feet['colour'], 0.7))
    if p.get('loin'):
        loincloth(s, p)
    elif p.get('bare'):
        bare(s, p)
    return s.im


def bare(s, p):
    """A naked body as Rust draws one with its censoring off: the skin and
    nothing over it, and at the bottom of the torso's front two texels a
    shade under the skin -- what is there, as a 7-texel face draws a nose,
    and no more. Behind, one texel of shadow where the legs part."""
    skin = p['skin']
    x, y, w, h = TORSO['front']
    for i in (w // 2 - 1, w // 2):
        s.put(x + i, y + h - 1, side_shade(shade(skin, 0.84), 'front'))
    x, y, w, h = TORSO['back']
    s.put(x + w // 2 - 1, y + h - 1, side_shade(shade(skin, 0.88), 'back'))
    s.put(x + w // 2, y + h - 1, side_shade(shade(skin, 0.88), 'back'))


def loincloth(s, p):
    """What a person has on when they have nothing on and the censoring is
    on (the client's setting, on by default as in Rust): a hide loincloth
    round the hips, tied with a thong. Everything else they wear is an item
    now, in the pack and on the body, and drawn over this from
    `garments.png`."""
    loin = p['loin']
    tie = shade(loin, 0.7)
    # The hips: the torso's two bottom rows, the upper one the thong.
    for name in SIDES:
        x, y, w, h = TORSO[name]
        for i in range(w):
            s.put(x + i, y + h - 2, side_shade(tie, name))
            s.put(x + i, y + h - 1, side_shade(loin, name))
    x, y, w, h = TORSO['bottom']
    s.rect(x, y, w, h, shade(loin, 0.8))
    # The top of each thigh, two rows, the front a row longer: the flap.
    for name in SIDES:
        x, y, w, h = LEG[name]
        for j in range(3 if name == 'front' else 2):
            for i in range(w):
                s.put(x + i, y + j, side_shade(shade(loin, 0.92 if j else 1.0), name))
    x, y, w, h = LEG['top']
    s.rect(x, y, w, h, loin)


def undress(p, censored=True):
    """A person as the world first sees them: their own skin, hair, face and
    ornaments, and none of the clothes `PEOPLE` was drawn in -- a player
    starts with nothing on, as in Rust, and dresses in what they make."""
    skin = p['skin']
    q = dict(p)
    top = dict(colour=skin, sleeve=0)
    for keep in ('beads',):
        if keep in p['top']:
            top[keep] = p['top'][keep]
    q['top'] = top
    q['legs'] = dict(colour=skin, rows=0)
    # Bare feet: the soles and the last row a shade down with the ground.
    q['feet'] = dict(colour=shade(skin, 0.82), rows=1)
    if censored:
        q['loin'] = p.get('loin_colour', HIDE)
    else:
        q['bare'] = True
    return q


def garments():
    """The garments' picture: one grey for every material, worn on the band
    a garment covers and tinted by it. Leather seams, a cap's crown, a hem,
    trousers' seams and a boot's laces, so a garment reads as made."""
    rng = random.Random(77)
    s = Sheet()
    base = (200, 200, 200)
    cloth = grain(rng, base, 0.05)
    # Head: the cap is the crown and the top three rows of the sides --
    # stitched round its rim, panels meeting at the crown.
    x, y, w, h = HEAD['top']
    s.rect(x, y, w, h, lambda i, j: shade(cloth(i, j), 1.0 if (i != 3 and j != 3) else 0.86))
    x, y, w, h = HEAD['bottom']
    s.rect(x, y, w, h, shade(base, 0.7))
    for name in SIDES:
        x, y, w, h = HEAD[name]
        for j in range(h):
            for i in range(w):
                c = side_shade(cloth(i, j), name)
                if j == 2:
                    c = side_shade(shade(base, 0.72), name)
                s.put(x + i, y + j, c)
    # Torso: a tunic, seams at the sides and a hem, a collar.
    for name in SIDES:
        x, y, w, h = TORSO[name]
        for j in range(h):
            for i in range(w):
                c = side_shade(cloth(i, j), name)
                if j == 0 or j == h - 1:
                    c = side_shade(shade(base, 0.8), name)
                if name in ('right', 'left') and i in (0, w - 1):
                    c = side_shade(shade(base, 0.88), name)
                if j == 6:
                    c = side_shade(shade(base, 0.7), name)
                s.put(x + i, y + j, c)
    x, y, w, h = TORSO['front']
    for j in range(1, 6):
        s.put(x + 2 + (j % 2), y + j, shade(base, 0.74))
    for face in ('top', 'bottom'):
        x, y, w, h = TORSO[face]
        s.rect(x, y, w, h, shade(base, 0.85))
    # Arms: the sleeve, cuffed at the elbow (the cover ends there).
    for name in SIDES:
        x, y, w, h = ARM[name]
        for j in range(h):
            for i in range(w):
                c = side_shade(cloth(i, j), name)
                if j == 4:
                    c = side_shade(shade(base, 0.74), name)
                s.put(x + i, y + j, c)
    for face in ('top', 'bottom'):
        x, y, w, h = ARM[face]
        s.rect(x, y, w, h, shade(base, 0.85))
    # Legs: trousers to row nine, the boot under it with its laces and sole.
    for name in SIDES:
        x, y, w, h = LEG[name]
        for j in range(h):
            for i in range(w):
                c = side_shade(cloth(i, j), name)
                if j < 9 and name in ('right', 'left') and i == (w - 1 if name == 'right' else 0):
                    c = side_shade(shade(base, 0.86), name)
                if j == 8:
                    c = side_shade(shade(base, 0.76), name)
                if j >= 9:
                    c = side_shade(shade(base, 0.9), name)
                    if name == 'front' and j == 10:
                        c = shade(base, 0.68)
                if j == h - 1:
                    c = side_shade(shade(base, 0.6), name)
                s.put(x + i, y + j, c)
    for face in ('top', 'bottom'):
        x, y, w, h = LEG[face]
        s.rect(x, y, w, h, shade(base, 0.62 if face == 'bottom' else 0.85))
    # The rucksack: a hide sack on a frame of sticks, the flap tied down.
    sack = grain(rng, (190, 190, 190), 0.07)
    for name in SIDES:
        x, y, w, h = PACK[name]
        for j in range(h):
            for i in range(w):
                c = side_shade(sack(i, j), name)
                if j == 0 or j == 2:
                    c = side_shade(shade(base, 0.7), name)
                if name in ('back', 'front') and i in (0, w - 1):
                    c = side_shade(shade(base, 0.55), name)
                s.put(x + i, y + j, c)
    x, y, w, h = PACK['back']
    s.put(x + 2, y + 3, shade(base, 0.6))
    s.put(x + 3, y + 3, shade(base, 0.6))
    for face in ('top', 'bottom'):
        x, y, w, h = PACK[face]
        s.rect(x, y, w, h, lambda i, j: shade(base, 0.55 if i in (0, w - 1) else 0.8))
    trim_patches(s)
    return s.im


# The patches the garments' standing pieces read (`player_model::Trim`):
# every face of a pauldron, a belt, a hood or a snowshoe reads the top-left
# w x h of one of these, a texel a sixteenth, so a patch is a material and
# not a net. Ten square because no face of any piece is longer than ten.
# Drawn with their own seed, after everything else, so adding them moved no
# texel of the garments that were already there.
SOFT = (52, 0)
PLATE = (52, 11)
LATTICE = (52, 22)


def trim_patches(s):
    rng = random.Random(91)
    base = (200, 200, 200)
    # Hide, wool, fur and cloth: the garments' own grain, with a darker
    # first row -- the seam or the turned edge a face starts at.
    soft = grain(rng, base, 0.06)
    x, y = SOFT
    s.rect(x, y, 10, 10, lambda i, j: shade(soft(i, j), 0.8 if j == 0 else 1.0))
    # Beaten metal: lighter than cloth, a bright rim along the first row
    # (the edge that catches the light), the shadow of the rolled edge under
    # it, and broad soft patches of hammering below. Not rivets: a row of
    # dark texels on a helmet's shell read as a second pair of eyes.
    plate = grain(rng, (214, 214, 214), 0.05)
    x, y = PLATE
    def metal(i, j):
        if j == 0:
            return shade(base, 1.12)
        if j == 1:
            return shade(plate(i, j), 0.86)
        return plate(i, j)
    s.rect(x, y, 10, 10, metal)
    # A snowshoe: a bent frame along the first row and column and rawhide
    # lacing across the rest, cords on every other row and column, the
    # gaps between them darker.
    x, y = LATTICE
    def lattice(i, j):
        if i == 0 or j == 0:
            return shade(base, 1.05)
        if i % 2 == 0 or j % 2 == 0:
            return shade(base, 0.82)
        return shade(base, 0.55)
    s.rect(x, y, 10, 10, lattice)


HIDE = (128, 88, 58)
LEATHER = (104, 72, 48)
FLAX = (178, 160, 118)
PEOPLE = [
    # 0: fair skin, brown hair, a hide tunic laced down the front.
    dict(skin=(214, 168, 132), hair=(92, 60, 38), hair_style='short', eyes=(70, 90, 120),
         top=dict(colour=HIDE, sleeve=5, laces=(70, 46, 30), belt=6, neck=True),
         belt_colour=(64, 42, 28), legs=dict(colour=LEATHER, rows=8, hem=True),
         feet=dict(colour=(84, 60, 42), rows=2, wraps=True)),
    # 1: tan skin, long black hair, a woven flax tunic, bare shins, sandals.
    dict(skin=(196, 146, 104), hair=(34, 28, 26), hair_style='long', eyes=(60, 44, 32), loin_colour=FLAX,
         top=dict(colour=FLAX, sleeve=3, belt=6, hem=True, neck=True),
         belt_colour=(110, 80, 46), legs=dict(colour=shade(FLAX, 0.9), rows=4, hem=True),
         feet=dict(colour=(126, 90, 56), rows=1)),
    # 2: dark skin, short curly hair, an ochre wrap at the hips, beads.
    dict(skin=(116, 76, 52), hair=(28, 22, 20), hair_style='curly', eyes=(48, 32, 24),
         top=dict(colour=(168, 92, 44), bare_chest=6, beads=[(186, 164, 120), (150, 56, 38), (186, 164, 120), (150, 56, 38)]),
         belt_colour=(120, 70, 36), legs=dict(colour=(168, 92, 44), rows=4, hem=True),
         feet=dict(colour=(96, 62, 42), rows=1)),
    # 3: pale skin, red braids, a grey fur vest, dark breeches.
    dict(skin=(226, 186, 160), hair=(150, 66, 34), hair_style='braids', eyes=(80, 120, 90),
         top=dict(colour=(132, 128, 120), sleeve=0, fur_edge=(176, 172, 160)),
         belt_colour=(70, 50, 34), legs=dict(colour=(74, 60, 50), rows=9, hem=True),
         feet=dict(colour=(96, 78, 62), rows=3, wraps=True)),
    # 4: olive skin, dark hair under a headband, a pale deerskin dress with a
    # fringe.
    dict(skin=(184, 140, 100), hair=(54, 36, 26), hair_style='band', band=(150, 60, 40), eyes=(70, 52, 34), loin_colour=(196, 162, 118),
         top=dict(colour=(196, 162, 118), sleeve=4, fringe=True, neck=True),
         belt_colour=(120, 84, 52), legs=dict(colour=(196, 162, 118), rows=5, hem=True),
         feet=dict(colour=(150, 112, 76), rows=2)),
    # 5: an elder: brown skin, white hair and beard, a bark-cloth robe.
    dict(skin=(160, 112, 80), hair=(208, 204, 196), hair_style='elder', beard=(196, 192, 184), eyes=(56, 44, 34),
         top=dict(colour=(96, 72, 54), sleeve=8, belt=5, hem=True),
         belt_colour=(150, 120, 80), legs=dict(colour=(96, 72, 54), rows=10),
         feet=dict(colour=(70, 52, 40), rows=2)),
    # 6: light skin, fair hair tied back, a woad-blue tunic, brown leggings.
    dict(skin=(220, 178, 146), hair=(196, 164, 98), hair_style='tied', band=(110, 76, 46), eyes=(70, 100, 140),
         top=dict(colour=(64, 84, 128), sleeve=5, belt=6, cuff=True, neck=True),
         belt_colour=(92, 64, 40), legs=dict(colour=(110, 82, 58), rows=8, wraps=(84, 62, 44)),
         feet=dict(colour=(80, 60, 44), rows=2, wraps=True)),
    # 7: dark brown skin, a shaved head, white clay paint, a spotted pelt.
    dict(skin=(98, 64, 44), hair=(40, 30, 26), hair_style='shaved', paint=(176, 162, 138), eyes=(40, 28, 22),
         mouth=(70, 40, 34), top=dict(colour=(196, 150, 84), sleeve=0, spots=(90, 62, 38)),
         belt_colour=(80, 56, 36), legs=dict(colour=(196, 150, 84), rows=5, hem=True),
         feet=dict(colour=(80, 54, 38), rows=1), armband=(200, 180, 120)),
]


def main():
    out = sys.argv[sys.argv.index("--out") + 1] if "--out" in sys.argv else OUT
    os.makedirs(out, exist_ok=True)
    pictures = []
    # Both sets every time: `skin_N` with the loincloth, which is what the
    # game draws while "Цензура наготы" is on (the default), and `bare_N`
    # without it (`player_model::BARE_FILES`). One seed for both, so the two
    # are the same person texel for texel above the hips.
    # `--sheet` previews the censored set; `--bare` previews the other.
    for n, p in enumerate(PEOPLE):
        im = person(undress(p, censored=True), 1000 + n)
        im.save(os.path.join(out, f'skin_{n}.png'))
        bare_im = person(undress(p, censored=False), 1000 + n)
        bare_im.save(os.path.join(out, f'bare_{n}.png'))
        pictures.append(bare_im if '--bare' in sys.argv else im)
    g = garments()
    g.save(os.path.join(out, 'garments.png'))
    pictures.append(g)
    if '--sheet' in sys.argv:
        out = sys.argv[sys.argv.index('--sheet') + 1]
        scale = 6
        sheet = Image.new('RGBA', ((W * scale + 8) * 3, (H * scale + 8) * 3), (50, 50, 50, 255))
        for i, im in enumerate(pictures):
            big = im.resize((W * scale, H * scale), Image.NEAREST)
            sheet.alpha_composite(big, ((i % 3) * (W * scale + 8) + 4, (i // 3) * (H * scale + 8) + 4))
        sheet.save(out)


if __name__ == '__main__':
    main()
