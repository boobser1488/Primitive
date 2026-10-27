"""The two bows' models, built in code: assets/models/items/bow.bbmodel and
composite_bow.bbmodel. Run from the repository root, after
tools/textures/draw_bow_stave.py (the files carry the pictures inline for Blockbench).

    python -I tools/models/build_bow_models.py

**Why a script and not Blockbench.** A limb that bends smoothly is a run of
short boxes, each turned to the curve at its own middle, each a little
narrower and thinner than the last. Placed by hand in an editor that is
twenty boxes whose angles and tapers have to agree with each other, and
the first time someone nudges one the curve has a knee in it. Here the curve
is one function and the boxes are cut from it, so a longer or a stronger bow
is a number changed.

**What the game reads off these files, and so what must not move**
(`logic::item_parts`, `engine::item_model::BowParts`):

* the locator `grip` at (4.4, 8, 8), inside a box of the group `handle` --
  every grip, the eye's and another player's, was tuned there;
* the group `string`: one straight box along y, whose two ends are where a
  drawn string is tied (`PartsModel::string_ends`). Each end has to sit on
  its limb's tip -- within a texel and a half of the stave's furthest reach
  and of the stave itself (`the_ends_of_the_eye_s_bowstring_are_the_tips_of_its_stave`)
  -- or the drawn string hangs in the air beside the bow;
* the whole stave about as tall as before (-2.4 .. 18.4 upright), since
  the eye's bow is scaled by its span, and the grip the furthest point from
  the string, since that is where a full draw puts the arrow's head.

The model stands upright inside the group `item`, turned -45 degrees about
z, as every tool does: the string down +x, the back of the bow towards -x.

Rejected: a limb as three stepped boxes (what the bow was). From the side it
was a staircase, and the taper -- the thing that says "bow" rather than
"bent stick" -- could not be in it, since a step has one width.
Rejected too: the limb as one long box turned once. Straight limbs read as
a crossbow's prod, and the string then meets them at an angle the eye
sees as a triangle.
"""
import base64
import json
import math
import os

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, os.pardir)
MODELS = os.path.join(ROOT, 'assets', 'models', 'items')
TEXTURES = os.path.join(ROOT, 'assets', 'textures')

# Where the bow is held, in the upright frame.
GRIP = (4.4, 8.0)


class Model:
    def __init__(self, name, tag, textures):
        self.name = name
        self.tag = tag
        self.textures = textures
        self.count = 0
        self.elements = []
        self.groups = []

    def uuid(self):
        self.count += 1
        return '00000000-0000-4000-8000-%s%06x' % (self.tag, self.count)

    def texture(self, path):
        return self.textures.index(path)

    def cube(self, name, lo, hi, faces, rotation=0.0, origin=None):
        if origin is None:
            origin = [(a + b) / 2 for a, b in zip(lo, hi)]
        e = {
            'name': name, 'box_uv': False, 'render_order': 'default', 'locked': False, 'export': True,
            'scope': 0, 'allow_mirror_modeling': True,
            'from': [round(v, 4) for v in lo], 'to': [round(v, 4) for v in hi],
            'autouv': 0, 'color': 0, 'origin': [round(v, 4) for v in origin],
            'faces': faces, 'type': 'cube', 'uuid': self.uuid(),
        }
        if rotation:
            e['rotation'] = [0, 0, round(rotation, 3)]
        self.elements.append(e)
        return e['uuid']

    def locator(self, name, at):
        u = self.uuid()
        self.elements.append({
            'name': name, 'position': list(at), 'rotation': [0, 0, 0], 'ignore_inherited_scale': False,
            'visibility': True, 'locked': False, 'scope': 0, 'uuid': u, 'type': 'locator',
        })
        return u

    def group(self, name, rotation=(0, 0, 0)):
        u = self.uuid()
        self.groups.append({
            'name': name, 'uuid': u, 'export': True, 'locked': False, 'scope': 0, 'selected': False,
            'visibility': True, '_static': {'properties': {}, 'temp_data': {}}, 'origin': [8, 8, 8],
            'rotation': list(rotation), 'color': 0, 'children': [], 'reset': False, 'shade': True,
            'mirror_uv': False, 'autouv': 0, 'isOpen': True, 'primary_selected': False,
        })
        return u

    def write(self, outliner):
        textures = []
        for i, path in enumerate(self.textures):
            with open(os.path.join(TEXTURES, path), 'rb') as f:
                source = 'data:image/png;base64,' + base64.b64encode(f.read()).decode('ascii')
            textures.append({
                'name': path, 'relative_path': '../../textures/' + path, 'folder': '', 'namespace': '',
                'id': str(i), 'group': '', 'scope': 0, 'width': 16, 'height': 16, 'uv_width': 16,
                'uv_height': 16, 'particle': False, 'use_as_default': False, 'layers_enabled': False,
                'sync_to_project': '', 'file_format': 'png', 'render_mode': 'default',
                'render_sides': 'auto', 'wrap_mode': 'limited', 'pbr_channel': 'color', 'fps': 7,
                'frame_time': 1, 'frame_order_type': 'loop', 'frame_order': '', 'frame_interpolate': False,
                'visible': True, 'internal': True, 'saved': True, 'uuid': self.uuid(), 'source': source,
            })
        doc = {
            'meta': {'format_version': '5.0', 'model_format': 'free', 'box_uv': False},
            'name': self.name, 'model_identifier': self.name, 'visible_box': [1, 1, 0],
            'variable_placeholders': '', 'multi_file_ruleset': '', 'variable_placeholder_buttons': [],
            'timeline_setups': [], 'unhandled_root_fields': {}, 'resolution': {'width': 16, 'height': 16},
            'elements': self.elements, 'groups': self.groups, 'outliner': outliner, 'textures': textures,
        }
        path = os.path.join(MODELS, self.name + '.bbmodel')
        with open(path, 'w', encoding='utf-8', newline='') as f:
            json.dump(doc, f, separators=(',', ':'))
        print(path)


def node(uuid, children):
    return {'uuid': uuid, 'isOpen': True, 'children': children}


def faces_all(tex, uv_side, uv_belly, uv_back, uv_end, mirror_side=True):
    """A box along y: the sides (south, north) show `uv_side`, the north one
    mirrored so the back of the bow is on the same hand from either side;
    east is the belly (towards the string), west the back."""
    l, t, r, b = uv_side
    return {
        'south': {'uv': [l, t, r, b], 'texture': tex},
        'north': {'uv': [r, t, l, b] if mirror_side else [l, t, r, b], 'texture': tex},
        'east': {'uv': list(uv_belly), 'texture': tex},
        'west': {'uv': list(uv_back), 'texture': tex},
        'up': {'uv': list(uv_end), 'texture': tex},
        'down': {'uv': list(uv_end), 'texture': tex},
    }


def limb_boxes(m, centre, n, width, depth, uv_rows, faces_for, prefix):
    """`n` boxes along the curve `centre(s)`, s from 0 (the grip) to 1 (the
    tip), both limbs: each a chord of the curve, turned to it about its own
    middle, overlapping the next by a little so a turn between two never
    opens a slit; `width(s)` across the bow's plane, `depth(s)` through it.
    The upper limb wears picture rows `uv_rows` tip to grip, the lower the
    same rows grip to tip -- the grain runs down the stave and out of the
    grip both ways."""
    ids = []
    for side, sign in (('upper', 1.0), ('lower', -1.0)):
        for k in range(n):
            s0, s1 = k / n, (k + 1) / n
            (x0, y0), (x1, y1) = centre(s0), centre(s1)
            y0, y1 = GRIP[1] + sign * y0, GRIP[1] + sign * y1
            mx, my = (x0 + x1) / 2, (y0 + y1) / 2
            length = math.hypot(x1 - x0, y1 - y0)
            # Turned so the box's own +y runs from the grip end to the tip
            # end on the upper limb (and tip to grip on the lower): about z,
            # positive turning +y towards -x.
            dx, dy = (x1 - x0), (y1 - y0)
            if sign < 0:
                dx, dy = -dx, -dy
            angle = -math.degrees(math.atan2(dx, dy))
            sm = (s0 + s1) / 2
            w, d = width(sm), depth(sm)
            over = 0.12 if k else 0.4
            lo = [mx - w / 2, my - length / 2 - over, 8 - d / 2]
            hi = [mx + w / 2, my + length / 2 + over, 8 + d / 2]
            # Rows of the picture: the upper limb's tip is the picture's top.
            r0, r1 = uv_rows
            if sign > 0:
                v0, v1 = r0 + (r1 - r0) * (1 - s1), r0 + (r1 - r0) * (1 - s0)
            else:
                v0, v1 = 16 - (r0 + (r1 - r0) * (1 - s0)), 16 - (r0 + (r1 - r0) * (1 - s1))
            ids.append(m.cube('%s %s %d' % (prefix, side, k + 1), lo, hi, faces_for(v0, v1), angle, [mx, my, 8]))
    return ids


def end_box(m, name, centre, sign, along, length, w, d, faces):
    """A box continuing the curve past its tip (`along` texels past s = 1,
    `length` long), turned as the last chord is."""
    (xa, ya), (xb, yb) = centre(0.97), centre(1.0)
    tx, ty = xb - xa, yb - ya
    norm = math.hypot(tx, ty)
    tx, ty = tx / norm, ty / norm
    cx = xb + tx * (along + length / 2)
    cy = GRIP[1] + sign * (yb + ty * (along + length / 2))
    angle = -math.degrees(math.atan2(tx, ty)) * sign
    lo = [cx - w / 2, cy - length / 2, 8 - d / 2]
    hi = [cx + w / 2, cy + length / 2, 8 + d / 2]
    return m.cube(name, lo, hi, faces, angle, [cx, cy, 8]), (cx, cy, tx, ty)


def tip_of(centre, past):
    """The point `past` texels beyond the curve's end along its last chord,
    upright-frame offsets from the grip (y as a distance)."""
    (xa, ya), (xb, yb) = centre(0.97), centre(1.0)
    tx, ty = xb - xa, yb - ya
    norm = math.hypot(tx, ty)
    return xb + tx / norm * past, yb + ty / norm * past


# ---------------------------------------------------------------- the self bow
def self_bow():
    """A yew longbow: a stiff wrapped handle, limbs that leave it
    tangentially and bend more towards the tips, narrowing to a third of
    their width, and a horn nock on each tip with the string's loop under
    it. The picture is `arms/bow_stave.png`: the stave in columns 0..7,
    the grip's wrap in 8..12, cord in 13, horn in 14..15."""
    STAVE, CORD = 'arms/bow_stave.png', 'tools/cord.png'
    m = Model('bow', '27a23b', [STAVE, CORD])
    t = m.texture(STAVE)
    half = 2.7          # the handle's half length
    reach = 9.5         # grip middle to the limb's end, along y

    def centre(s):
        # Out of the handle with no knee, the bend growing towards the
        # tip: x rises as s^1.7, which is a limb working along its length
        # rather than a hinge at the handle.
        return GRIP[0] + 3.2 * s ** 1.7, half + (reach - half) * s

    width = lambda s: 1.32 - 0.5 * s
    depth = lambda s: 1.12 - 0.42 * s

    def limb_faces(v0, v1):
        return faces_all(t, (0.5, v0, 7.5, v1), (2.5, v0, 5.5, v1), (0.0, v0, 1.5, v1), (3.0, 7.0, 5.0, 8.0))

    item = m.group('item', (0, 0, -45))
    handle = m.group('handle')
    string = m.group('string')

    limbs = limb_boxes(m, centre, 5, width, depth, (0.0, 7.0), limb_faces, 'limb')

    # The handle: a strap wound on the slant, and a whipping of cord at each
    # end where the limb leaves it.
    gx, gy = GRIP
    wrap = faces_all(t, (8.0, 1.0, 13.0, 15.0), (8.0, 1.0, 13.0, 15.0), (8.0, 1.0, 13.0, 15.0), (8.0, 0.0, 13.0, 2.0))
    grip_box = m.cube('grip', [gx - 0.78, gy - half, 7.22], [gx + 0.78, gy + half, 8.78], wrap)
    grip_at = m.locator('grip', [gx, gy, 8])
    whips = []
    for name, y in (('whipping upper', gy + half), ('whipping lower', gy - half)):
        cord = faces_all(t, (13.0, 0.0, 14.0, 3.0), (13.0, 0.0, 14.0, 3.0), (13.0, 0.0, 14.0, 3.0), (13.0, 0.0, 14.0, 1.0), False)
        whips.append(m.cube(name, [gx - 0.88, y - 0.32, 7.12], [gx + 0.88, y + 0.32, 8.88], cord))

    # The nocks: a horn cap over each tip, a shoulder where the cap starts
    # and a narrower point above it; the string's loop sits in the groove
    # under the shoulder.
    nocks = []
    tips = []
    for side, sign in (('upper', 1.0), ('lower', -1.0)):
        horn = faces_all(t, (14.0, 1.0, 16.0, 6.0), (14.0, 1.0, 16.0, 6.0), (14.0, 1.0, 16.0, 6.0), (14.0, 0.0, 16.0, 1.0), False)
        point = faces_all(t, (14.0, 0.0, 16.0, 2.0), (14.0, 0.0, 16.0, 2.0), (14.0, 0.0, 16.0, 2.0), (14.0, 0.0, 16.0, 1.0), False)
        loop = faces_all(t, (13.0, 4.0, 14.0, 7.0), (13.0, 4.0, 14.0, 7.0), (13.0, 4.0, 14.0, 7.0), (13.0, 4.0, 14.0, 5.0), False)
        u, _ = end_box(m, 'nock %s' % side, centre, sign, -0.3, 0.8, 0.96, 0.86, horn)
        p, _ = end_box(m, 'nock point %s' % side, centre, sign, 0.5, 0.38, 0.62, 0.6, point)
        lp, _ = end_box(m, 'string loop %s' % side, centre, sign, -0.62, 0.4, width(1.0) + 0.2, depth(1.0) + 0.2, loop)
        nocks += [u, p, lp]
        tips.append(tip_of(centre, -0.3))

    # The string: straight, tip groove to tip groove, a fifth of a texel
    # thick, in the nocks' grooves on their belly side.
    top = gy + tips[0][1]
    bottom = gy - tips[1][1]
    sx = tips[0][0] + 0.4
    s_faces = faces_all(m.texture(CORD), (4, 2, 5, 13), (4, 2, 5, 13), (4, 2, 5, 13), (4, 7, 5, 8), False)
    s_box = m.cube('string', [sx - 0.11, bottom, 7.89], [sx + 0.11, top, 8.11], s_faces, 0.0, [sx, 8, 8])

    outliner = [node(item, limbs + [node(handle, [grip_box, grip_at] + whips)] + nocks + [node(string, [s_box])])]
    m.write(outliner)
    print('  self bow: string %.2f..%.2f at x %.2f' % (bottom, top, sx))


# ----------------------------------------------------------- the composite bow
def composite_bow():
    """A short horn-and-sinew bow: limbs bent harder than the self bow's and
    shorter, ending in stiff straight ears (siyahs) set off the curve at a
    knee -- the angular outline that says "composite" from across a
    clearing, where the self bow is one smooth arc. The sides show the
    wooden core (`furniture/post.png`), the belly is horn and the back
    sinew (`arms/bow_stave.png`), the ears end in pale bone nocks, and a
    bone bridge on the belly of each knee is what the string lies on.

    Rejected: ears turned back past upright, as a strung Asiatic bow's
    are. Then the string runs from the nock over the bridge and bends
    there, which one straight `string` box cannot say -- and the drawn
    string (`BowParts`), straight from nock to fingers, passed through
    the knee whenever the draw was short. Ears leaning a little towards
    the string keep the nock on the line the bridges are on, so the string
    is one box, and the knee still reads."""
    STAVE, POST, CORD = 'arms/bow_stave.png', 'furniture/post.png', 'tools/cord.png'
    m = Model('composite_bow', 'a968f3', [POST, STAVE, CORD])
    t_post, t_stave = m.texture(POST), m.texture(STAVE)
    half = 2.6
    reach = 7.0

    def centre(s):
        # Harder at the handle than the self bow, because the sinew lets it.
        return GRIP[0] + 2.5 * s ** 1.3, half + (reach - half) * s

    width = lambda s: 1.3 - 0.36 * s
    depth = lambda s: 1.14 - 0.3 * s

    def wood(v0, v1, belly=(14.0, 8.0, 16.0, 11.0), back=(13.0, 8.0, 14.0, 16.0)):
        f = faces_all(t_post, (6.6, v0, 8.6, v1), belly, back, (6.75, 7.5, 7.95, 8.5))
        f['east']['texture'] = t_stave
        f['west']['texture'] = t_stave
        return f

    item = m.group('item', (0, 0, -45))
    handle = m.group('handle')
    string = m.group('string')
    limbs = limb_boxes(m, centre, 4, width, depth, (1.0, 7.0), lambda v0, v1: wood(v0 * 0.9, v1 * 0.9), 'limb')

    gx, gy = GRIP
    wrap = faces_all(t_stave, (8.0, 1.0, 13.0, 15.0), (8.0, 1.0, 13.0, 15.0), (8.0, 1.0, 13.0, 15.0), (8.0, 0.0, 13.0, 2.0))
    grip_box = m.cube('grip', [gx - 0.8, gy - half, 7.22], [gx + 0.8, gy + half, 8.78], wrap)
    grip_at = m.locator('grip', [gx, gy, 8])
    whips = []
    for name, y in (('whipping upper', gy + half), ('whipping lower', gy - half)):
        cord = faces_all(t_stave, (13.0, 0.0, 14.0, 3.0), (13.0, 0.0, 14.0, 3.0), (13.0, 0.0, 14.0, 3.0), (13.0, 0.0, 14.0, 1.0), False)
        whips.append(m.cube(name, [gx - 0.9, y - 0.3, 7.1], [gx + 0.9, y + 0.3, 8.9], cord))

    # The knee and the ear. The limb leaves its last box at thirty-odd
    # degrees off upright; the ear stands at six, and a short knee box at
    # the angle between closes the corner the turn would open.
    (xa, ya), (kx, ky) = centre(0.95), centre(1.0)
    limb_angle = math.atan2(kx - xa, ky - ya)
    ear_angle = math.radians(6)
    knee_angle = (limb_angle + ear_angle) / 2
    ear_len = 3.1
    w_ear, d_ear = 0.84, 0.82
    ears = []
    nocks = []
    for side, sign in (('upper', 1.0), ('lower', -1.0)):
        def put(name, along, angle, length, w, d, faces, start=(kx, ky)):
            # A box `length` long whose middle is `along` from `start` in
            # the direction `angle` off upright, mirrored for the lower limb.
            cx = start[0] + math.sin(angle) * along
            cy = start[1] + math.cos(angle) * along
            Y = gy + sign * cy
            return m.cube('%s %s' % (name, side), [cx - w / 2, Y - length / 2, 8 - d / 2], [cx + w / 2, Y + length / 2, 8 + d / 2],
                          faces, -math.degrees(angle) * sign, [cx, Y, 8])
        ears.append(put('knee', 0.15, knee_angle, 1.0, width(1.0) - 0.04, depth(1.0), wood(1.0, 2.0)))
        ear_faces = wood(1.0, 5.0, belly=(14.0, 8.0, 16.0, 12.0), back=(13.0, 8.0, 14.0, 12.0))
        ear_start = (kx + math.sin(knee_angle) * 0.45, ky + math.cos(knee_angle) * 0.45)
        ears.append(put('ear', ear_len / 2, ear_angle, ear_len, w_ear, d_ear, ear_faces, ear_start))
        # The nock: bone, over the ear's end.
        bone = faces_all(t_stave, (14.0, 12.0, 16.0, 15.0), (14.0, 12.0, 16.0, 15.0), (14.0, 12.0, 16.0, 15.0), (14.0, 15.0, 16.0, 16.0), False)
        ears.append(put('nock', ear_len - 0.3, ear_angle, 0.9, w_ear + 0.14, d_ear + 0.1, bone, ear_start))
        nocks.append((ear_start[0] + math.sin(ear_angle) * (ear_len - 0.55), ear_start[1] + math.cos(ear_angle) * (ear_len - 0.55)))
        # The bridge: a bone pad on the knee's belly, which the string
        # lies on.
        bridge = faces_all(t_stave, (14.0, 12.0, 16.0, 14.0), (14.0, 12.0, 16.0, 14.0), (14.0, 12.0, 16.0, 14.0), (14.0, 12.0, 16.0, 13.0), False)
        nx, ny = math.cos(knee_angle), -math.sin(knee_angle)
        off = width(1.0) / 2 + 0.12
        ears.append(put('string bridge', 0.0, knee_angle, 0.7, 0.36, 0.7, bridge,
                        (kx + nx * off, ky + ny * off)))

    # The string: over the bridges' faces, to the nocks.
    bridge_x = kx + math.cos(knee_angle) * (width(1.0) / 2 + 0.3)
    sx = bridge_x + 0.11
    top = gy + nocks[0][1]
    bottom = gy - nocks[1][1]
    s_faces = faces_all(m.texture(CORD), (4, 2, 5, 13), (4, 2, 5, 13), (4, 2, 5, 13), (4, 7, 5, 8), False)
    s_box = m.cube('string', [sx - 0.11, bottom, 7.89], [sx + 0.11, top, 8.11], s_faces, 0.0, [sx, 8, 8])

    outliner = [node(item, limbs + [node(handle, [grip_box, grip_at] + whips)] + ears + [node(string, [s_box])])]
    m.write(outliner)
    print('  composite: string %.2f..%.2f at x %.2f; nock x %.2f (its belly %.2f)' % (bottom, top, sx, nocks[0][0], nocks[0][0] + (w_ear + 0.14) / 2))


if __name__ == '__main__':
    self_bow()
    composite_bow()
