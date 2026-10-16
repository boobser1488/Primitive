"""Writes `assets/models/furniture/lean_to.bbmodel` and prints the collider
table for `primitive_shared/src/building/lean_to.rs` (`BOXES`).

    python tools/lean_to_model.py            # writes the model, prints BOXES
    python tools/lean_to_model.py --check    # prints BOXES only

The lean-to is a canopy of spruce boughs (lapnik) a body stands under, on
four posts, with its sides and its back pitched down to the ground: "под
навесом можно стоять". Everything is in sixteenths of the anchor cell,
written mouth toward +z: the anchor's row is z 0..16, the mouth's 16..32,
the tail's -16..0, and the top row of cells is over the front two rows only,
so nothing behind z 0 may stand higher than 16.

**Whole sixteenths, every box** (`logic::voxel_grid`): a pitched side is one
turn about its foot, and its courses are laid end to end along the slope in
that one turned frame, so where one course ends the next begins exactly and
no two of them share a plane over any area (`logic::model_overlap`).

The collider is fitted here, over the model's own boxes, so the two are made
by one hand: `lean_to_tests` holds every drawn point inside it and every face
of it near something drawn.
"""
import json
import math
import sys

UNDER = 30          # the canopy's frame underneath: a body of 1.8 on the
                    # bed's sixteenth has its head at 29.8
TOP = 32            # the top of the top row of cells
BED_TOP = 1
ZB = 13             # the back crossbar's middle: the canopy runs from here to the mouth
SIDE_FOOT = 13      # the sides meet the ground this far out from the canopy's edge
SIDE_LEN = 33       # ...along a slope this long, from the foot to the canopy
BACK_FOOT = -10     # the back meets the ground here
BACK_LEN = 38

elements = []
inside = []


def uid(n):
    return "00000000-0000-4000-8000-0003a7%06x" % n


def faces(texture):
    return {f: {"uv": [0, 0, 16, 16], "texture": texture} for f in ["north", "east", "south", "west", "up", "down"]}


def box(name, frm, to, texture, rotation=None, origin=None, shaded=False):
    for a, b in zip(frm, to):
        assert a == int(a) and b == int(b) and b > a, (name, frm, to)
    e = {
        "name": name,
        "type": "cube",
        "uuid": uid(len(elements)),
        "from": [int(v) for v in frm],
        "to": [int(v) for v in to],
        "origin": [round(v, 4) for v in (origin or [(a + b) / 2 for a, b in zip(frm, to)])],
        "faces": faces(texture),
    }
    if rotation is not None:
        e["rotation"] = [round(v, 4) for v in rotation]
    elements.append(e)
    if shaded:
        inside.append(e["uuid"])
    return e


POLE, LEAVES = 0, 1

# ---- the frame: four posts, two crossbars, rafters between them ----
for name, x0, z0 in [("front left", -1, 29), ("front right", 15, 29), ("back left", -1, ZB - 1), ("back right", 15, ZB - 1)]:
    box(f"post {name}", [x0, 0, z0], [x0 + 2, UNDER, z0 + 2], POLE)
for name, z0 in [("front", 29), ("back", ZB - 1)]:
    box(f"crossbar {name}", [-2, UNDER, z0], [18, UNDER + 1, z0 + 2], POLE)
for k, x in enumerate([2, 6, 9, 13]):
    box(f"rafter {k}", [x, UNDER, ZB + 1], [x + 1, UNDER + 1, 29], POLE)
box("canopy", [-2, UNDER + 1, ZB - 1], [18, TOP, 32], LEAVES)

# ---- the sides: one turn each about the foot, courses end to end ----
side_rise = UNDER + 0.5
side_angle = math.degrees(math.asin(side_rise / SIDE_LEN))
run = math.sqrt(SIDE_LEN ** 2 - side_rise ** 2)
foot_l = (-2 + 1 - run, 0.0)          # where the left side's foot is
foot_r = (18 - 1 + run, 0.0)
back_angle = math.degrees(math.asin((UNDER + 0.5) / BACK_LEN))


def z_hip(h):
    """Where the back's slope stands at height h."""
    return BACK_FOOT + h / math.tan(math.radians(back_angle))


def x_hip(h):
    """How far in from its foot the left side stands at height h."""
    return foot_l[0] + h / math.tan(math.radians(side_angle))


COURSES = [(0, 11), (11, 22), (22, SIDE_LEN)]
for k, (a, b) in enumerate(COURSES):
    mid = (a + b) / 2 * math.sin(math.radians(side_angle))
    # The top course stops a texel behind the back crossbar's face, and the
    # back's top course a texel inside the crossbars' ends: in their planes
    # they would be faces fighting over one (`model_overlap`).
    back = math.floor(z_hip(mid)) if k + 1 < len(COURSES) else ZB
    fx, fy = foot_l
    box(f"side left course {k}", [round(fx) + a, 0, back], [round(fx) + b, 1, 32], LEAVES, [0, 0, side_angle], [round(fx), 0, 16])
    fx, fy = foot_r
    box(f"side right course {k}", [round(fx) - b, 0, back], [round(fx) - a, 1, 32], LEAVES, [0, 0, -side_angle], [round(fx), 0, 16])
# The back: along +z from its foot, turned up about x, in courses of its own.
BACK = [(0, 13), (13, 26), (26, BACK_LEN)]
for k, (a, b) in enumerate(BACK):
    mid = (a + b) / 2 * math.sin(math.radians(back_angle))
    xl = math.floor(x_hip(mid)) if k + 1 < len(BACK) else 0
    box(f"back course {k}", [xl, 0, BACK_FOOT + a], [16 - xl, 1, BACK_FOOT + b], LEAVES, [-back_angle, 0, 0], [8, 0, BACK_FOOT])

# Poles under the courses, leaning on the crossbars' ends and the back crossbar.
# Not against the posts: a pole's face in the plane of a post's face, over
# the same patch, is two faces fighting over one plane (`model_overlap`).
for name, z0 in [("front", 27), ("back", ZB + 2)]:
    box(f"side pole left {name}", [round(foot_l[0]), -1, z0], [round(foot_l[0]) + SIDE_LEN, 0, z0 + 1], POLE, [0, 0, side_angle], [round(foot_l[0]), 0, 16])
    box(f"side pole right {name}", [round(foot_r[0]) - SIDE_LEN, -1, z0], [round(foot_r[0]), 0, z0 + 1], POLE, [0, 0, -side_angle], [round(foot_r[0]), 0, 16])
for k, x in enumerate([3, 12]):
    box(f"back pole {k}", [x, -1, BACK_FOOT], [x + 1, 0, BACK_FOOT + BACK_LEN], POLE, [-back_angle, 0, 0], [8, 0, BACK_FOOT])
# A stick thrown over each side to hold its boughs down.
for name, sign in [("left", 1), ("right", -1)]:
    fx = round(foot_l[0]) if sign > 0 else round(foot_r[0])
    a = 15
    lo, hi = (fx + a, fx + a + 1) if sign > 0 else (fx - a - 1, fx - a)
    back = math.ceil(z_hip(a * math.sin(math.radians(side_angle)))) + 1
    box(f"holding stick {name}", [lo, 1, back], [hi, 2, 31], POLE, [0, 0, sign * side_angle], [fx, 0, 16])

# ---- the bed of boughs ----
box("bed of boughs", [3, 0, -4], [13, BED_TOP, 30], LEAVES, shaded=True)

model = {
    "meta": {"format_version": "4.5", "model_format": "free", "box_uv": False},
    "name": "lean_to",
    "model_identifier": "lean_to",
    "resolution": {"width": 16, "height": 16},
    "elements": elements,
    "outliner": [e["uuid"] for e in elements if e["uuid"] not in inside]
    + [{"name": "inside", "uuid": uid(0xFFF), "origin": [8.0, 0.0, 8.0], "children": inside}],
    "textures": [
        {"name": "pole", "uuid": uid(0xF00), "id": "0", "path": "", "mode": "bitmap", "render_mode": "default", "visible": True},
        {"name": "leaves", "uuid": uid(0xF01), "id": "1", "path": "", "mode": "bitmap", "render_mode": "default", "visible": True},
    ],
}


# ---- the collider: what the model's boxes fill, column by column ----
def turned(e):
    f, t = e["from"], e["to"]
    corners = [[(f, t)[i >> a & 1][a] for a in range(3)] for i in range(8)]
    rot = e.get("rotation")
    if not rot:
        return corners
    axis = max(range(3), key=lambda a: abs(rot[a]))
    ang = math.radians(rot[axis])
    u, v = (axis + 1) % 3, (axis + 2) % 3
    o = e["origin"]
    out = []
    for c in corners:
        du, dv = c[u] - o[u], c[v] - o[v]
        d = list(c)
        d[u] = o[u] + du * math.cos(ang) - dv * math.sin(ang)
        d[v] = o[v] + du * math.sin(ang) + dv * math.cos(ang)
        out.append(d)
    return out


def inside_element(e, p):
    rot = e.get("rotation")
    q = list(p)
    if rot:
        axis = max(range(3), key=lambda a: abs(rot[a]))
        ang = -math.radians(rot[axis])
        u, v = (axis + 1) % 3, (axis + 2) % 3
        o = e["origin"]
        du, dv = p[u] - o[u], p[v] - o[v]
        q[u] = o[u] + du * math.cos(ang) - dv * math.sin(ang)
        q[v] = o[v] + du * math.sin(ang) + dv * math.cos(ang)
    return all(e["from"][a] - 1e-6 <= q[a] <= e["to"][a] + 1e-6 for a in range(3))


COLUMN = 2
boxes = []
for e in elements:
    # The bed of boughs is trodden into, not stood on: a step onto a ledge
    # a sixteenth high is a step the collider tries at its full height, and
    # under a canopy a body's height and a half-cell up there is no room for
    # it -- the bed stopped everyone at the mouth.
    if e.get("rotation") or e["name"].startswith(("canopy", "crossbar", "rafter", "bed")):
        continue
    lo = [max(e["from"][0], -16), max(e["from"][1], 0), max(e["from"][2], -16)]
    hi = [min(e["to"][0], 32), min(e["to"][1], 32), min(e["to"][2], 32)]
    boxes.append((lo, hi))
boxes.append(([-2, UNDER, ZB - 1], [18, TOP, 32]))
pitched = [(e, turned(e)) for e in elements if e.get("rotation")]
STEP = 0.25
columns = {}
for ix in range(-16 // COLUMN, 32 // COLUMN):
    for iz in range(-16 // COLUMN, 32 // COLUMN):
        x0, z0 = ix * COLUMN, iz * COLUMN
        candidates = []
        for e, c in pitched:
            if max(p[0] for p in c) < x0 or min(p[0] for p in c) > x0 + COLUMN:
                continue
            if max(p[2] for p in c) < z0 or min(p[2] for p in c) > z0 + COLUMN:
                continue
            candidates.append((e, min(p[1] for p in c), max(p[1] for p in c)))
        if not candidates:
            continue
        ys = []
        n = int(COLUMN / STEP)
        for i in range(n + 1):
            for j in range(n + 1):
                x, z = x0 + i * STEP, z0 + j * STEP
                for e, ylo, yhi in candidates:
                    y = math.floor(ylo / STEP) * STEP
                    while y <= yhi + 1e-6:
                        if inside_element(e, (x, y, z)):
                            ys.append(y)
                        y += STEP
        if not ys:
            continue
        lo = max(min(ys) - STEP, 0.0)
        hi = min(max(ys) + STEP, 32.0 if z0 >= 0 else 16.0)
        if hi - lo > 1e-3:
            columns[(ix, iz)] = (math.floor(lo * 4) / 4, math.ceil(hi * 4) / 4)
strips = []
for ix in sorted({k[0] for k in columns}):
    run_ = None
    for iz in range(-16 // COLUMN, 32 // COLUMN + 1):
        h = columns.get((ix, iz))
        if run_ and h == run_[2] and iz == run_[1] + 1:
            run_ = (run_[0], iz, h)
            continue
        if run_:
            strips.append((ix, run_[0], run_[1], run_[2]))
        run_ = (iz, iz, h) if h else None
strips.sort(key=lambda r: (r[1], r[2], r[3], r[0]))
merged = []
for ix, z0, z1, h in strips:
    if merged and merged[-1][2:5] == (z0, z1, h) and merged[-1][1] == ix - 1:
        merged[-1] = (merged[-1][0], ix, z0, z1, h)
    else:
        merged.append((ix, ix, z0, z1, h))
for x0, x1, z0, z1, h in merged:
    boxes.append(([x0 * COLUMN, h[0], z0 * COLUMN], [x1 * COLUMN + COLUMN, h[1], z1 * COLUMN + COLUMN]))

if "--check" not in sys.argv:
    with open("assets/models/furniture/lean_to.bbmodel", "w", encoding="utf-8", newline="\n") as f:
        json.dump(model, f, indent=1)
        f.write("\n")
print(f"// {len(elements)} elements, {len(boxes)} boxes; sides at {side_angle:.2f} degrees, back at {back_angle:.2f}")
print(f"const BOXES: [([f32; 3], [f32; 3]); {len(boxes)}] = [")
for lo, hi in boxes:
    fmt = lambda v: ", ".join(f"{float(x):.2f}" for x in v)
    print(f"    ([{fmt(lo)}], [{fmt(hi)}]),")
print("];")
