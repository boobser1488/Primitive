#!/usr/bin/env python3
"""Writes assets/models/animals/horse.bbmodel, horse_stallion.bbmodel and
horse_tack.bbmodel: the horse, the herd stallion and everything a horse
wears, from one set of numbers so the three agree (`logic::model_notes`
says why each box is where it is).

The stallion is the mare with `heavy` set -- the same boxes in the same
order, which `a_stallion_is_the_mare_with_a_heavier_neck_and_mane` holds
it to. Every face cuts its piece of the sheet one texel to a sixteenth;
coat faces cut it by height, so the shading drawn down a tile
(`tools/textures/draw_horse.py`) is the shading down the horse.

Run from the repository root (or pass it): python tools/models/horse_model.py
"""
import json, sys, os

ROOT = sys.argv[1] if len(sys.argv) > 1 else '.'
OUT = os.path.join(ROOT, 'assets', 'models', 'animals')
LIFT = 12.8

# Skin cells (column, row) of the 4x3 sheet.
HIDE, HEAD, HEAD_M, FACE = (0, 0), (1, 0), (2, 0), (3, 0)
SNOUT, NOSE, EAR, HOOF = (0, 1), (1, 1), (2, 1), (3, 1)
FUR = (0, 2)

FACES = ['north', 'east', 'south', 'west', 'up', 'down']


def face_size(f, t, face):
    sx, sy, sz = (t[0] - f[0], t[1] - f[1], t[2] - f[2])
    if face in ('north', 'south'):
        return sx, sy
    if face in ('east', 'west'):
        return sz, sy
    return sx, sz


def hide_cut(f, t, face):
    """Where on a coat-like cell a face starts: by height, so the shading
    painted down the cell (dark along the back, warm along the belly) lands
    on the body where it belongs."""
    top = t[1]
    row = max(0, min(15, int(round(24 - top))))
    if face == 'up':
        row = 0
    if face == 'down':
        row = 12
    col = int(abs(f[2]) + abs(f[0])) % 8
    return col, row


def box(name, f, t, joint, skins=None, cuts=None):
    """skins: dict face -> cell (default HIDE); cuts: dict face -> (cx, cy)."""
    skins = skins or {}
    cuts = cuts or {}
    faces = {}
    for face in FACES:
        cell = skins.get(face, skins.get('all', HIDE))
        if face in cuts:
            cx, cy = cuts[face]
        elif cell in (HIDE, FUR, SNOUT, HOOF):
            cx, cy = hide_cut(f, t, face)
            if cell == FUR:
                cy = (cy * 3 + int(abs(f[2]))) % 8
            if cell == SNOUT:
                cy = 4 if face not in ('up', 'down') else 2
            if cell == HOOF:
                # Sides cut from the bottom of the picture, so every hoof
                # meets the ground with the same rows of horn.
                cy = 2 if face in ('up', 'down') else 16 - face_size(f, t, face)[1]
        else:
            w, h = face_size(f, t, face)
            cx, cy = max(0, (16 - w) // 2), max(0, (16 - h) // 2)
        w, h = face_size(f, t, face)
        u0, v0 = cell[0] * 16 + cx, cell[1] * 16 + cy
        faces[face] = {'uv': [u0, v0, u0 + w, v0 + h], 'texture': 0}
    return {'name': name, 'from': list(f), 'to': list(t), 'origin': list(joint), 'faces': faces}


def mirror(b, name):
    f, t = b['from'], b['to']
    nb = json.loads(json.dumps(b))
    nb['name'] = name
    nb['from'] = [-t[0], f[1], f[2]]
    nb['to'] = [-f[0], t[1], t[2]]
    nb['origin'] = [-b['origin'][0], b['origin'][1], b['origin'][2]]
    # The two sides swap pictures, so an eye or an ear stays where it is.
    nb['faces']['east'], nb['faces']['west'] = b['faces']['west'], b['faces']['east']
    return nb


NECK = (0, 18, -10)
HEAD_DROP = 1


def mare(heavy=False):
    """The horse's boxes, by group, in drawing order. `heavy` is the herd
    stallion: the same boxes, the neck, chest, mane and forelock heavier."""
    w = 1 if heavy else 0
    still = [
        box('body', (-4, 13, -10), (4, 23, 11), (0, 23, 0.5)),
        box('belly', (-3, 12, -5), (3, 13, 7), (0, 13, 0)),
        box('chest', (-3 - w, 13, -12), (3 + w, 16, -10), (0, 16, -11)),
        box('withers', (-2, 23, -10), (2, 25, -5), (0, 25, -7.5)),
        box('croup', (-3, 23, 4), (3, 24, 11), (0, 24, 7.5)),
        box('rump', (-3, 14, 11), (3, 23, 13), (0, 23, 12)),
        box('shoulder right', (4, 15, -10), (5, 21, -5), (4.5, 21, -7.5)),
        None,  # shoulder left
        box('hip right', (4, 16, 5), (5, 22, 11), (4.5, 22, 8)),
        None,  # hip left
        box('tail', (-1, 20, 13), (1, 23, 15), (0, 22, 13), {'all': FUR}),
        box('tail fall', (-1, 9, 14), (1, 20, 16), (0, 22, 13), {'all': FUR}),
        box('tail strand left', (-2, 11, 14), (-1, 19, 15), (-1.5, 22, 13), {'all': FUR}),
        box('tail strand right', (1, 12, 14), (2, 19, 15), (1.5, 22, 13), {'all': FUR}),
        box('tail tip', (-1, 7, 15), (1, 9, 16), (0, 22, 13), {'all': FUR}),
    ]
    still[7] = mirror(still[6], 'shoulder left')
    still[9] = mirror(still[8], 'hip left')

    head = [
        # The neck, rising from the withers to the poll: wide at its root,
        # narrowing as it climbs, the crest arched over it.
        box('neck', (-3 - w, 16, -15), (3 + w, 25, -10), NECK),
        box('neck middle', (-2, 19, -18), (2, 27, -15), NECK),
        box('neck upper', (-2, 23, -20), (2, 29, -18), NECK),
        box('throat', (-2, 20, -20), (2, 23, -18), NECK),
        box('mane', (-1, 25, -14), (1, 26 + w, -10), NECK, {'all': FUR}),
        box('mane middle', (-1, 27, -18), (1, 28 + w, -15), NECK, {'all': FUR}),
        box('mane upper', (-1, 29, -20), (1, 30, -18), NECK, {'all': FUR}),
        box('mane fall', (3 + w, 22, -14), (4 + w, 25, -10), NECK, {'all': FUR}),
        box('mane fall middle', (2, 24 - w, -18), (3, 27, -15), NECK, {'all': FUR}),
        # The head, angled down from the poll: the cranium with the eye, the
        # round of the cheek under it, the long face, and the soft muzzle
        # hanging lowest.
        box('head', (-3, 25, -23), (3, 29, -20), NECK,
            {'east': HEAD, 'west': HEAD_M, 'north': FACE},
            {'east': (5, 6), 'west': (8, 6), 'north': (5, 2)}),
        box('jaw', (-3, 21, -22), (3, 25, -19), NECK),
        box('face', (-2, 22, -27), (2, 26, -23), NECK, {'north': FACE}, {'north': (6, 7)}),
        box('muzzle', (-2, 19, -29), (2, 22, -26), NECK,
            {'all': SNOUT, 'north': NOSE}, {'north': (6, 5)}),
        box('lip', (-1, 18, -28), (1, 19, -25), NECK, {'all': SNOUT}),
        box('forelock', (-1, 25, -25), (1, 30 + w, -24), NECK, {'all': FUR}),
        box('ear left', (-3, 29, -22), (-2, 31, -21), (-2.5, 18, -10), {'all': EAR},
            {f: ((7, 5) if f == 'north' else (2, 5)) for f in FACES}),
        box('ear right', (2, 29, -22), (3, 31, -21), (2.5, 18, -10), {'all': EAR},
            {f: ((8, 5) if f == 'north' else (2, 5)) for f in FACES}),
    ]
    # The head carried a texel lower than it was drawn first, so the ears'
    # tips are the top of the hit box (`Species::half_extents`).
    lowered = {'neck upper', 'throat', 'mane upper', 'head', 'jaw', 'face', 'muzzle', 'lip', 'forelock', 'ear left', 'ear right'}
    for b in head:
        if b['name'] in lowered:
            b['from'][1] -= HEAD_DROP
            b['to'][1] -= HEAD_DROP

    def fore(side):
        x0, x1 = (-3, -1) if side == 'left' else (1, 3)
        j = ((x0 + x1) / 2, 15, -7.5)
        return [
            box(f'foreleg {side}', (x0, 9, -9), (x1, 15, -6), j),
            box(f'fore knee {side}', (x0, 7, -9), (x1, 9, -6), j),
            box(f'fore cannon {side}', (x0, 3, -8), (x1, 7, -6), j, {'all': FUR}),
            box(f'fore fetlock {side}', (x0, 2, -8), (x1, 3, -5), j, {'all': FUR}),
            box(f'fore hoof {side}', (x0, 0, -9), (x1, 2, -6), j, {'all': HOOF}),
        ]

    def hind(side):
        x0, x1 = (-3, -1) if side == 'left' else (1, 3)
        j = ((x0 + x1) / 2, 16, 9)
        return [
            box(f'hind leg {side}', (x0, 10, 7), (x1, 16, 10), j),
            box(f'hock {side}', (x0, 7, 9), (x1, 10, 12), j),
            box(f'hind cannon {side}', (x0, 3, 9), (x1, 7, 11), j, {'all': FUR}),
            box(f'hind fetlock {side}', (x0, 2, 9), (x1, 3, 12), j, {'all': FUR}),
            box(f'hind hoof {side}', (x0, 0, 8), (x1, 2, 11), j, {'all': HOOF}),
        ]

    return [
        ('still', still),
        ('head', head),
        ('leg_front', fore('left') + hind('right')),
        ('leg_back', hind('left') + fore('right')),
    ]


def uuid(seed, n):
    return '00000000-0000-4000-8000-%012x' % (seed * 0x100000 + n)


def write(path, doc):
    text = json.dumps(doc, indent=2, ensure_ascii=False).replace('\n', '\r\n') + '\r\n'
    with open(path, 'w', encoding='utf-8', newline='') as fh:
        fh.write(text)


def animal_doc(name, seed, groups):
    elements, outliner = [], []
    n = 0
    for gi, (gname, boxes) in enumerate(groups):
        children = []
        for b in boxes:
            e = {'name': b['name'], 'type': 'cube', 'uuid': uuid(seed, n), 'from': b['from'], 'to': b['to'],
                 'origin': b['origin'], 'faces': b['faces']}
            elements.append(e)
            children.append(e['uuid'])
            n += 1
        outliner.append({'name': gname, 'uuid': uuid(seed, 0x80000 + gi), 'origin': [0, LIFT, 0], 'children': children})
    root = {'name': name, 'uuid': uuid(seed, 0xF0F0), 'origin': [0, LIFT, 0], 'children': outliner}
    return {
        'meta': {'format_version': '4.5', 'model_format': 'free', 'box_uv': False},
        'name': name, 'model_identifier': name,
        'resolution': {'width': 64, 'height': 48},
        'elements': elements, 'outliner': [root],
        'textures': [{'name': 'horse.png', 'uuid': uuid(seed, 0xF0F1), 'id': '0', 'path': '', 'mode': 'bitmap',
                      'render_mode': 'default', 'visible': True, 'relative_path': '../../textures/animals/horse.png'}],
    }


# ---- the tack ----
WOOL, LEATHER, IRON = 0, 1, 2


def strap(name, f, t, material):
    faces = {}
    start = 2 if material == LEATHER else 0
    for face in FACES:
        w, h = face_size(f, t, face)
        faces[face] = {'uv': [start, start, start + w, start + h], 'texture': material}
    c = [(f[i] + t[i]) / 2 for i in range(3)]
    return {'name': name, 'from': list(f), 'to': list(t), 'origin': c, 'faces': faces}


def sides(name, f, t, material):
    right = strap(name, f, t, material)
    left = strap(name, (-t[0], f[1], f[2]), (-f[0], t[1], t[2]), material)
    return [left, right]


def tack_groups():
    saddle = [
        strap('pad', (-5, 21, -6), (5, 24, 4), WOOL),
        strap('seat', (-3, 24, -5), (3, 25, 5), LEATHER),
        # The seat dips between the pommel in front and the cantle behind,
        # each rising in two steps -- the curve of a saddle, in boxes.
        strap('pommel', (-3, 25, -5), (3, 26, -3), LEATHER),
        strap('cantle', (-3, 25, 2), (3, 26, 5), LEATHER),
        strap('cantle rise', (-3, 26, 4), (3, 27, 5), LEATHER),
        *sides('flap', (5, 18, -3), (6, 23, 2), LEATHER),
        *sides('girth strap', (4, 11, -2), (5, 17, 0), LEATHER),
        strap('girth', (-4, 11, -2), (4, 12, 0), LEATHER),
        *sides('girth buckle', (5, 15, -2), (6, 16, 0), IRON),
    ]
    unridden = [
        *sides('stirrup leather', (6, 17, 0), (7, 22, 1), LEATHER),
        *sides('stirrup', (6, 13, -1), (8, 14, 2), IRON),
        *sides('stirrup bar', (6, 14, -1), (7, 17, 0), IRON),
        *sides('stirrup bar', (6, 14, 1), (7, 17, 2), IRON),
    ]
    ridden = [
        *sides('stirrup leather', (6, 18, -3), (7, 22, -2), LEATHER),
        *sides('stirrup', (6, 14, -4), (8, 15, -2), IRON),
        *sides('stirrup bar', (6, 15, -5), (7, 18, -4), IRON),
        *sides('stirrup bar', (6, 15, -2), (7, 18, -1), IRON),
    ]
    bags = [
        *sides('bag', (5, 15, 6), (7, 22, 10), LEATHER),
        *sides('bag lid', (4, 22, 6), (7, 23, 10), LEATHER),
        *sides('bag buckle', (7, 20, 7), (8, 21, 8), IRON),
        strap('bag strap', (-4, 24, 6), (4, 25, 8), LEATHER),
    ]
    d = HEAD_DROP
    halter = [
        strap('noseband', (-3, 21 - d, -26), (3, 27 - d, -25), LEATHER),
        *sides('cheekpiece', (3, 23 - d, -25), (4, 24 - d, -21), LEATHER),
        *sides('cheekpiece', (3, 24 - d, -21), (4, 29 - d, -20), LEATHER),
        strap('headpiece', (-4, 29 - d, -21), (4, 30 - d, -20), LEATHER),
        strap('browband', (-3, 28 - d, -24), (3, 29 - d, -23), LEATHER),
    ]
    reins = [*sides('bit ring', (2, 19 - d, -28), (3, 21 - d, -27), IRON)]
    # The reins, from the rings at the corners of the mouth up the side of
    # the head and over the neck to the rider's hands above the withers: a
    # stair of short straps, since a box here lies square. A texel outside
    # the cheekpieces and the stallion's neck, so no strap shares a plane
    # with them; joined to the ring by a stub across the muzzle's side.
    reins += sides('rein', (3, 19 - d, -28), (4, 20 - d, -27), LEATHER)
    stairs = [(19 - d + k, -27 + round(12 * k / 8), -27 + round(12 * (k + 1) / 8)) for k in range(8)]
    stairs += [(27 - d, -15, -12), (28 - d, -12, -9), (29 - d, -9, -6)]
    for y, za, zb in stairs:
        reins += sides('rein', (4, y, za), (5, y + 1, zb), LEATHER)
    return [
        ('saddle', saddle, (0, 0)),
        ('saddle unridden', unridden, (0, 0)),
        ('saddle ridden', ridden, (0, 0)),
        ('bags', bags, (0, 0)),
        ('halter', halter, (NECK[1], NECK[2])),
        ('halter ridden', reins, (NECK[1], NECK[2])),
    ]


def tack_doc(seed=0x5):
    elements, children = [], []
    n = 0
    for gi, (gname, straps, joint) in enumerate(tack_groups()):
        members = []
        for s in straps:
            e = {'name': s['name'], 'type': 'cube', 'uuid': uuid(seed, n),
                 'from': list(s['from']), 'to': list(s['to']), 'origin': list(s['origin']),
                 'faces': s['faces']}
            elements.append(e)
            members.append(e['uuid'])
            n += 1
        origin = [0, LIFT, 0] if joint == (0, 0) else [0, joint[0], joint[1]]
        children.append({'name': gname, 'uuid': uuid(seed, 0x1000 + gi), 'origin': origin, 'children': members})
    root = {'name': 'horse tack', 'uuid': uuid(seed, 0xF0), 'origin': [0, LIFT, 0], 'children': children}
    textures = [{'name': m, 'uuid': uuid(seed, 0x2000 + i), 'id': str(i), 'path': '', 'mode': 'bitmap',
                 'render_mode': 'default', 'visible': True} for i, m in enumerate(['wool', 'leather', 'iron'])]
    return {'meta': {'format_version': '4.5', 'model_format': 'free', 'box_uv': False},
            'name': 'horse tack', 'model_identifier': 'horse tack', 'resolution': {'width': 16, 'height': 16},
            'elements': elements, 'outliner': [root], 'textures': textures}


write(os.path.join(OUT, 'horse.bbmodel'), animal_doc('horse', 0xA2D, mare(False)))
write(os.path.join(OUT, 'horse_stallion.bbmodel'), animal_doc('horse stallion', 0x3, mare(True)))
write(os.path.join(OUT, 'horse_tack.bbmodel'), tack_doc())
print('written')
