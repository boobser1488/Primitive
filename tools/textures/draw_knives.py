"""The knives, redrawn: four icons, the flint head, and one picture the
four 3D models' blades wear (tools/knife_blades.png).

One drawing in five light levels (0 spine shadow .. 4 the honed edge),
worn by every metal through its own five-step ramp, so copper, bronze and
iron are the same knife in three metals. Flint is the same outline knapped:
the levels come from flake scars instead of a ground bevel.

The models' boxes are Blockbench's and are not touched here: `--models`
only points each knife's blade, tip and point at its four columns of
knife_blades.png, the north face's uv turned over so that the edge is on
the same side seen from either face.

Rejected: an ingot's face cut to the blade (what the models wore). One
colour each side, no edge and no spine, so a knife in the hand read as a
bar of metal; and a picture a knife would be a fourth of the layers for the
same four columns.

Usage, from the repository root:
    python -I tools/textures/draw_knives.py            # the pictures
    python -I tools/textures/draw_knives.py --models   # and the four .bbmodel files
"""
import sys, os, json, base64
from PIL import Image

OUT = 'assets/textures'


def mix(a, b, t):
    return tuple(round(a[i] * (1 - t) + b[i] * t) for i in range(3))


def ramp(mid, warm=(255, 240, 210)):
    """Five steps of one metal: spine shadow, dark, flat, bevel, edge."""
    f = [0.50, 0.72, 0.93, 1.12, 1.28]
    out = []
    for i, k in enumerate(f):
        c = tuple(min(255, round(v * k)) for v in mid)
        if i >= 3:
            c = mix(c, warm, 0.18 if i == 3 else 0.42)
        out.append(c)
    return out


METAL = {
    'copper': ramp((198, 112, 64)),
    'bronze': ramp((194, 146, 72)),
    'iron': ramp((150, 152, 158), warm=(240, 244, 250)),
}
# Flint from the flake's own greys (tools/flint_flake.png), its glint a
# little colder than the stone.
FLINT = [(34, 34, 41), (58, 59, 68), (92, 94, 106), (128, 132, 145), (166, 171, 184)]

# The handle: the copper tools' haft browns, lighter where the light falls.
WOOD = [(78, 56, 34), (112, 83, 50), (152, 116, 72)]
# The wrap under the blade: on the metals the copper tools' own pale
# lashing, so a knife sits in the set beside the axe and the pick; on flint
# straw, as the model's binding wears plants/straw.png. A leather-brown wrap
# was tried and vanished into the haft.
LEATHER = [(150, 136, 104), (187, 174, 143), (216, 207, 183)]
STRAW = [(124, 106, 66), (186, 164, 100), (226, 210, 152)]

# ---- the icon ---------------------------------------------------------
# a = x - y runs along the knife (handle bottom-left, tip top-right),
# c = x + y across it; the upper-left side (small c) is the cutting edge.
# The spine runs straight and drops to the point (a drop point), the edge
# swells into a belly and rises to meet it, so the point lies on the line
# of the haft. A spine held straight to the point drew a sabre.
EDGE = {-1: 14, 0: 14, 1: 14, 2: 14, 3: 14, 4: 13, 5: 13, 6: 13, 7: 13, 8: 13,
        9: 14, 10: 14, 11: 15, 12: 15, 13: 15}
SPINE = {a: 17 for a in EDGE}
SPINE.update({11: 17, 12: 16, 13: 15})


def blade_level(a, c, flint):
    e = EDGE[a]
    w, d = SPINE[a] - e, c - e
    if flint:
        # Flake scars three cells long, struck from the edge and from the
        # back: each a lit face with a dark line where the next one took
        # it off, the back's scars a step behind the edge's so the two
        # meet in a ridge. The edge is retouched: every third cell a notch.
        p = (a + 1) % 3
        if d == 0:
            return 2 if p == 2 else 4
        if d == w:
            return 0
        if 2 * d <= w:
            return (3, 3, 1)[p]
        return (2, 2, 1)[(p + 1) % 3]
    if d == 0:
        return 3 if a <= 0 else 4      # the heel is not honed
    if d == w:
        return 0
    if d == w - 1 and w >= 3:
        return 1
    if d == 1:
        return 3
    # One band of sheen across the flat, square to the blade.
    return 3 if a in (5, 6) else 2


def icon(blade, wrap, flint, handle=True, shift=0):
    im = Image.new('RGBA', (16, 16), (0, 0, 0, 0))
    for y in range(16):
        for x in range(16):
            a, c = x - y - shift, x + y
            col = None
            if a in EDGE and EDGE[a] <= c <= SPINE[a]:
                col = blade[blade_level(a, c, flint)]
            elif not handle:
                pass
            elif -4 <= a <= -2 and 14 <= c <= 17:
                # The wrap: turns square to the haft, the outer cells
                # rounding away into shadow.
                lv = 2 if a != -3 else 1
                if c in (14, 17):
                    lv -= 1
                col = wrap[lv]
            elif -12 <= a <= -5 and c in (15, 16):
                col = WOOD[2 if c == 15 else 1]
            elif a == -13 and c in (15, 16):
                col = WOOD[0]                     # the butt, end grain
            if col:
                im.putpixel((x, y), col + (255,))
    return im


# ---- the models' blades ------------------------------------------------
# Four columns a material, in the order the files are named: flint, copper,
# bronze, iron. Column 0 is the cutting edge's own thin face, 1 the bevel,
# 2 the flat, 3 the spine. A front face takes columns 1..3 (edge to spine),
# the edge face column 0, the spine face column 3.
def blade_columns(ramp_, flint):
    cols = [[0] * 16 for _ in range(4)]
    for v in range(16):
        if flint:
            # Scars four rows long, the flat's a row behind the bevel's so
            # the line between two runs aslant across the blade. The icon's
            # three-cell scars, worn here a row each, drew a chessboard down
            # the blade in the hand; four rows and one step of shade apart
            # is a knapped face.
            cols[0][v] = 3 if v % 4 == 3 else 4
            cols[1][v] = 2 if v % 4 == 3 else 3
            cols[2][v] = 1 if v % 4 == 0 else 2
            cols[3][v] = 1
        else:
            tip = v < 3
            cols[0][v] = 4
            cols[1][v] = 4 if tip else 3
            cols[2][v] = 3 if tip or v in (6, 7) else 2
            cols[3][v] = 1 if v < 13 else 0
    return [[ramp_[cols[k][v]] for v in range(16)] for k in range(4)]


def blades_sheet(materials):
    im = Image.new('RGBA', (16, 16))
    for g, (r, flint) in enumerate(materials):
        cols = blade_columns(r, flint)
        for k in range(4):
            for v in range(16):
                im.putpixel((4 * g + k, v), cols[k][v] + (255,))
    return im


def save(im, rel):
    path = os.path.join(OUT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    im.save(path)


GROUP = {'flint': 0, 'copper': 1, 'bronze': 2, 'iron': 3}
# Rows of the picture each piece wears: the point at the top, the blade
# texel for unit down the picture.
ROWS = {'point': (0.0, 0.9), 'tip': (0.8, 3.0), 'blade': (3.0, 12.2)}
PNG = 'assets/textures/tools/knife_blades.png'


def update_models():
    for name, g in GROUP.items():
        path = 'assets/models/items/%s_knife.bbmodel' % name
        text = open(path, encoding='utf-8').read()
        compact = '\n' not in text
        d = json.loads(text)
        tex = d['textures'][2]
        tex['name'] = 'tools/knife_blades.png'
        tex['relative_path'] = '../../textures/tools/knife_blades.png'
        if tex.get('source'):
            tex['source'] = 'data:image/png;base64,' + base64.b64encode(open(PNG, 'rb').read()).decode()
        x0 = 4 * g
        for e in d['elements']:
            if e.get('name') not in ROWS:
                continue
            v0, v1 = ROWS[e['name']]
            # The point is narrower than the edge-to-spine strip: bevel and flat.
            hi = x0 + (3 if e['name'] == 'point' else 4)
            f = e['faces']
            f['south']['uv'] = [x0 + 1, v0, hi, v1]
            f['north']['uv'] = [hi, v0, x0 + 1, v1]   # seen from -z: +x on the left
            f['west']['uv'] = [x0, v0, x0 + 1, v1]    # the cutting edge
            f['east']['uv'] = [x0 + 3, v0, x0 + 4, v1]  # the spine
            f['up']['uv'] = [x0 + 1, v0, hi, v0 + 0.5]
            f['down']['uv'] = [x0 + 1, v0, hi, v0 + 0.5]
            for face in f.values():
                assert face.get('texture') == tex['uuid'] or face.get('texture') == 2, (name, e['name'])
        out = json.dumps(d, separators=(',', ':'), ensure_ascii=False) if compact else json.dumps(d, indent=1, ensure_ascii=False)
        open(path, 'w', encoding='utf-8').write(out)
        print(path)


if __name__ == '__main__':
    save(icon(FLINT, STRAW, True), 'tools/flint_knife.png')
    save(icon(FLINT, STRAW, True, handle=False, shift=-6), 'tools/flint_knife_head.png')
    for m in ('copper', 'bronze', 'iron'):
        save(icon(METAL[m], LEATHER, False), 'tools/%s_knife.png' % m)
    save(blades_sheet([(FLINT, True), (METAL['copper'], False),
                       (METAL['bronze'], False), (METAL['iron'], False)]),
         'tools/knife_blades.png')
    if '--models' in sys.argv:
        update_models()
