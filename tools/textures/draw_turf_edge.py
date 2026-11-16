#!/usr/bin/env python3
"""Draws the cut edge of turf: assets/textures/terrain/*_edge.png.

What the riser of a turf step wears -- the face between one lip of a
hillside and the next one down (`ground::turf_wraps_the_side`). It was the
top's own picture, so every step of a meadow was green on the same green
and a hillside of them read as mush ("сливаются в кашу"); before that it
was the side's picture, soil under a fringe, and a hillside read as brown
stripes. This is the thing between: the edge of a mat of grass, blades
hanging over it, the thatch and the roots in the shade under them, and the
soil only where the step is tall enough to show it.

**A recolouring, not a new drawing** (the pack's rule): every colour here
is one of the top's or the side's own, so the climate tint -- which the
shader weighs by how green a texel is -- lands on it exactly as it lands on
the turf round it, and the soil is the soil the side already had.

**The rows are the design.** A side face of a part-height block wears the
top rows of its picture, as many as it is tall (`mesh::side_crop`), so a
quarter step shows rows 0..3, a half step 0..7 and a whole block all
sixteen. Rows 0..3 are therefore the picture of four risers in five: blades
standing in vertical strokes, lit at their tips and darker between, which
is a different grain from the top's speckle at every distance. The dark
line of thatch comes next, just past where a half step ends, and the soil
comes last, for the steep banks where a slope is a bank.

**The thatch is never the last row of a riser.** It was drawn at rows 6..9,
right where a half step ends, as "the contact shadow a step casts at its own
foot" -- in the soil's two darkest colours, nearly black. The renderer
already darkens that foot (occlusion, the sun's shadow), and the painted
shadow under it came out as a dashed black line along the foot of every half
step, which a player took for a slot in the mesh with the void showing
through ("чёрная линия вдоль края блока травы";
`no_riser_of_a_hillside_ends_on_the_thatch`). So the blades now reach past a
half step in every column, the thatch lies at rows 8..10 -- inside the face
of a three-quarter riser, never at its foot -- and its two colours are the
thatch's alone: the soil under it is drawn from the rest of the palette, so
the foot of a three-quarter riser is soil and not a gap either.

**And the cut of the turf**, which is the turf's *side* picture
(`grass_side.png`, `dry_turf_side.png`): what every open face of turf wears
that is not a short riser of a hillside -- a cliff's brow, the wall of a pit,
a whole step, a bank. It was soil under a green fringe that dripped down the
face, which is the one picture by which anybody shown this game called it a
copy of another one in three seconds. A cut through real turf has no grass on
it: the mat ends at the brow, under it is a dark band of humus threaded with
roots, and under that the brown soil. So the cut is the dirt block's own
picture (its rows are the soil of every turf side already, byte for byte),
darkened to humus in its top rows, with the turf's thatch along the very top
and pale roots reaching down through the band. The dry turf's band is
thinner and paler, as the dry country's soil is.

Run from the repository root:  python tools/textures/draw_turf_edge.py
"""

import os
import random
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
TERRAIN = os.path.join(HERE, os.pardir, os.pardir, "assets", "textures", "terrain")
N = 16


def luma(c):
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def palette(picture, rows, keep):
    """The distinct colours of some rows of a picture, dark to light, that
    `keep` accepts."""
    seen = set()
    for y in rows:
        for x in range(N):
            c = picture.getpixel((x, y))[:3]
            if keep(c):
                seen.add(c)
    return sorted(seen, key=luma)


def draw(top_name, side_name, out_name, is_blade):
    top = Image.open(os.path.join(TERRAIN, top_name)).convert("RGBA")
    # The soil is the dirt block's: rows 7..15 of the old fringed sides were
    # the dirt's rows exactly, and its palette below row 6 the dirt's
    # palette, so reading the dirt draws these edges to the byte while the
    # sides themselves are redrawn as cuts (`draw_cut`).
    side = Image.open(os.path.join(TERRAIN, side_name)).convert("RGBA")
    blades = palette(top, range(N), lambda c: True)
    soil = palette(side, range(6, N), lambda c: not is_blade(c))
    # The soil under the thatch, without the thatch's two colours: shaded
    # dirt matched to the whole palette came out as the thatch's near-black
    # in a third of the texels, at the foot of a three-quarter riser too.
    body = soil[2:]
    # A fixed seed per picture: the file is an asset, and running this
    # again must write the same bytes.
    rng = random.Random(out_name)
    out = Image.new("RGBA", (N, N))
    # How far each column's blades hang: to row 8 or 9 -- past the first
    # half, so a quarter and a half step are grass from edge to edge -- and a
    # few strands reach on down past three quarters. Never 10 or 11: the
    # thatch two rows under a blade would end a three-quarter riser.
    # (Six choices and three, as before, so the seeded stream draws every
    # other texel as it did.)
    reach = [rng.choice([8, 8, 8, 9, 9, 9]) for _ in range(N)]
    for x in rng.sample(range(N), 3):
        reach[x] = rng.choice([12, 13, 14])
    for x in range(N):
        # Blades are two texels wide at most; a lone texel between two of
        # them is the dark gap, and it shifts every few columns.
        gap = (x % 3 == 2) != (x >= 8)
        for y in range(N):
            if y < reach[x]:
                # Lit at the tips and darker toward the root: the blade's own
                # length in the palette, from its lighter end down.
                depth = y / max(reach[x], 1)
                index = int(round((len(blades) - 1) * (0.95 - 0.8 * depth)))
                if gap:
                    index -= 4
                index += rng.choice([-1, 0, 0, 1])
                colour = blades[max(0, min(len(blades) - 1, index))]
            elif y < reach[x] + 2:
                # The thatch: dead blades and the first roots, in the shade
                # of the living ones. The darkest soil there is, and only
                # here (`body` below).
                colour = soil[rng.choice([0, 0, 1])]
            else:
                colour = side.getpixel((x, y))[:3]
                # Shaded a little under the overhang, less further down.
                shade = 0.82 + 0.18 * min(1.0, (y - reach[x] - 2) / 5)
                colour = min(body, key=lambda c: abs(luma(c) - luma(colour) * shade))
                # A root, now and then, in the soil's lightest colour.
                if rng.random() < 0.07:
                    colour = soil[-1]
            out.putpixel((x, y), colour + (255,))
    out.save(os.path.join(TERRAIN, out_name))
    print("wrote", out_name)


def green(c):
    return c[1] > c[0] + 20 and c[1] > c[2] + 20


def straw(c):
    return c[0] > 120


def draw_cut(top_name, out_name, band, humus_from, is_blade, root_colour):
    """The open side of a turf: the mat's own edge along the top row and a
    short fringe of its blades over the next two, `band` rows of humus under
    the edge (the soil palette's darker colours, from `humus_from` up), roots
    through it, and the dirt's own rows below, shaded a little where the band
    ends.

    **The fringe came back, a little of it.** The cut was a row of dead
    thatch over a band of humus in the soil's three darkest colours, which
    from a player's eye was a near-black stripe under every brow: "измени
    эту текстуру и добавь немного бахромы из травы соответствующего цвета".
    So the top row is the living mat in the top's own colours, blades hang
    one texel in most columns and two in a few, and the humus starts a
    colour up from the darkest. Still not the fringe that dripped half way
    down the face (the module note): two rows at the most, and the shader
    takes blades away again per column of the world (`cut_fringe`), so a
    bank is not one fringe stamped along it. The top's own colours, so the
    climate's tint and the seasons' pictures (`draw_seasons.py`) carry the
    fringe with the meadow."""
    top = Image.open(os.path.join(TERRAIN, top_name)).convert("RGBA")
    dirt = Image.open(os.path.join(TERRAIN, "dirt.png")).convert("RGBA")
    blades = palette(top, range(N), is_blade)
    soil = palette(dirt, range(N), lambda c: True)
    rng = random.Random(out_name)
    # How far the mat's blades hang in each column: one texel in seven
    # columns of ten, two in a third of those, in runs rather than as teeth
    # -- a column takes its neighbour's length half the time.
    hang = []
    for x in range(N):
        if x and rng.random() < 0.5:
            hang.append(hang[-1])
        else:
            roll = rng.random()
            hang.append(0 if roll < 0.3 else 2 if roll > 0.77 else 1)
    # **The band is level, rows 1..band, in every column.** Its ragged
    # lower edge and the strands hanging from it are the shader's, per
    # texel column of the world (`cut_fringe` in shader.wgsl), so that no
    # two cuts are one picture stamped twice; a ragged edge drawn here would
    # be the same rag on every block of a bank, and a row the picture had
    # already darkened is a row the shader could not give back to the soil.
    depth = [band] * N
    # Roots: two one-texel threads in the band, a little past it at most,
    # each with one kink -- what is left of the strands where the shader
    # does not hang them (the phone, and a long way off). Straight and long
    # they read as pale sticks driven into the soil -- the first draft, at
    # six rows and a colour two steps over the soil's lightest.
    roots = set()
    for x in rng.sample(range(1, N - 1, 3), 2):
        y, end = rng.choice([1, 2]), depth[x] + rng.choice([0, 1, 2])
        kink = rng.choice([2, 3])
        while y <= end:
            if y == kink:
                x += rng.choice([-1, 1])
            roots.add((x, y))
            y += 1
    out = Image.new("RGBA", (N, N))
    for x in range(N):
        for y in range(N):
            under = dirt.getpixel((x, y))[:3]
            if y == 0:
                # The mat's edge: the top's own colours, the lighter half,
                # as the brow of the meadow seen from the side.
                colour = blades[rng.randrange(len(blades) // 2, len(blades))]
            elif y <= hang[x]:
                # A blade over the brow, in the shade of the mat: the top's
                # darker half, the darkest at its tip.
                colour = blades[rng.randrange(0, max(1, len(blades) // 2 - (y - 1) * 2))]
            elif y <= depth[x]:
                # Humus: the soil's own darkest colours, ranked by the
                # dirt's light under it so the grain of the dirt carries
                # through the band instead of a flat stripe.
                rank = sorted(soil, key=luma).index(min(soil, key=lambda c: abs(luma(c) - luma(under))))
                colour = soil[humus_from + min(2, rank * 3 // len(soil))]
            else:
                colour = under
                # Shaded under the band for two rows, less further down.
                gap = y - depth[x]
                if gap <= 2:
                    colour = min(soil, key=lambda c: abs(luma(c) - luma(under) * (0.78 + 0.1 * gap)))
            if (x, y) in roots:
                colour = root_colour
            out.putpixel((x, y), colour + (255,))
    out.save(os.path.join(TERRAIN, out_name))
    print("wrote", out_name)


draw("grass_top.png", "dirt.png", "grass_edge.png", green)
draw("dry_turf_top.png", "dirt.png", "dry_turf_edge.png", straw)
# The cuts: the meadow's humus is the soil's three darkest colours, the dry
# country's paler; both three rows, and `cut_fringe` reaches a fourth.
draw_cut("grass_top.png", "grass_side.png", band=3, humus_from=1, is_blade=green, root_colour=(92, 72, 50))
draw_cut("dry_turf_top.png", "dry_turf_side.png", band=3, humus_from=2, is_blade=straw, root_colour=(100, 80, 56))
