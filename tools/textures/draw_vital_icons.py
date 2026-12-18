"""Draws the marks for hunger, thirst and health: a stomach, a drop of
water and a heart.

    python tools/textures/draw_vital_icons.py            # writes assets/textures/ui/{stomach,drop,heart,tab_*}.png
    python tools/textures/draw_vital_icons.py --sheet out.png    # all three at 8x, and small

**The heart came last, and is the stomach recoloured.** Health was a
five-cell heart (`hud::ICON_HEALTH`) beside the stomach and the drop, and
next to them it read as a placeholder -- "сделай нормальную текстуру
сердца". It is drawn by the same recipe from its own silhouette, in the
stomach's palette pushed from flesh to blood: the same outline weight, the
same four steps and the same pair of pixels for a glint, so the three sit
together as one set rather than as two pictures and a stamp.

**Why pictures, after five-by-five marks.** The meters' marks were drawn
on a five-cell grid because that was all the room a mark beside a strip
had (`hud::ICON_GRID`), and at five cells hunger had to be a *bowl* --
the first cut, a haunch, was the same blob as the drop and the
thermometer. The owner asked for the two things a body actually runs out
of: a stomach and a drop of water, sixteen by sixteen, in the game's
own hand. A stomach does not exist at five cells; at sixteen it is a
bag with a tube in at the top and out at the side, which is what makes
it a stomach and not a bean.

**How they are drawn: a silhouette, and a rule for the light.** Each is a
mask -- a picture of the stomach's outline, the drop's circle-and-cone --
and everything else is one recipe, the one the game's items use
(`.claude/skills/pixel-textures`): an outline a pixel wide in the darkest
tone, light from the upper left (`0.55 * depth - 0.35 * x - 0.45 * y`) cut
into a four-step palette, a darker rim along the bottom, and one glint.
One recipe for both is why they sit beside each other as a pair rather
than as two artists' work. No lone dots, no arcs: the glint is a pair of
pixels, and the shading is steps.

**Why the outline is the darkest thing in them.** At the HUD's size a mark
is twelve pixels for sixteen texels, over a dark leather panel, and over
the world on a phone; a silhouette with a hard dark edge and a pale core
survives being shrunk, and one shaded softly to its edge turns into a
smudge of its average colour.
"""
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent.parent
OUT = ROOT / "assets" / "textures" / "ui"
N = 16

# The stomach: the bag fat at the lower left, the gullet coming down into
# its top right, the lesser curve cut into its right side, and the outlet
# leaving at the lower right and turning up. `#` is inside.
STOMACH = """
................
..........####..
..........####..
..........####..
.....#########..
...##########...
..#########.....
.#########......
.##########.....
############....
#############...
###############.
.##############.
.###########....
..#########.....
....#####.......
"""

STOMACH_PALETTE = [  # outline, dark, mid, light, glint
    (78, 26, 34), (150, 58, 66), (194, 92, 94), (224, 134, 124), (248, 196, 180),
]
# The stomach's, a step redder and darker: blood rather than flesh. Kept
# apart from the bleeding mark's flat red (`hud::BLEEDING_INK`) by its
# shading -- a lit, outlined heart and a flat red drop are two shapes.
HEART_PALETTE = [
    (70, 14, 22), (140, 30, 40), (190, 52, 56), (226, 96, 90), (250, 196, 184),
]
DROP_PALETTE = [
    (18, 38, 82), (38, 88, 162), (66, 136, 210), (118, 184, 236), (226, 242, 255),
]

# The heart: two lobes and a point, fourteen rows of the sixteen, the cleft
# between the lobes two texels wide so it survives being drawn at twelve.
HEART = """
................
..####....####..
.######..######.
################
################
################
################
.##############.
..############..
...##########...
....########....
.....######.....
......####......
.......##.......
................
................
"""


# ---- the pack's four tabs: the body, the bundle, the rucksack, the path ----
#
# **Marks of their own, drawn by this recipe, rather than four block
# icons.** The rail used to stand a bandage, a stone axe, a rucksack and an
# iron ingot in its tabs -- pictures of things, made to sit in a slot, each
# in its own light and palette, and an ingot does not say "the path from
# stone to iron" to anybody. The tabs are the interface's own words, so
# they are drawn as the interface's own marks: the same outline, the same
# four steps, the same glint as the stomach and the drop beside the meters,
# which is what makes the rail read as one set. And a picture in the skin
# is the same picture in `ui::snapshot` as on the glass, where a block icon
# was a grey plate in every layout review.

# A figure, arms apart from the body by a texel so it reads as a person at
# twelve pixels rather than as a bottle.
BODY = """
................
......####......
.....######.....
.....######.....
......####......
...##########...
..############..
..###.####.###..
..###.####.###..
..###.####.###..
..##..####..##..
.....######.....
....###..###....
....###..###....
....###..###....
................
"""
BODY_PALETTE = [  # linen over skin: what a body page is about
    (66, 42, 30), (150, 104, 78), (196, 150, 114), (226, 190, 148), (248, 226, 194),
]

# A bundle of belongings tied at the neck: everything a player owns before
# they own a bag.
BUNDLE = """
................
................
......#..#......
.......##.......
......####......
.....######.....
...##########...
..############..
.##############.
.##############.
.##############.
.##############.
.##############.
..############..
...##########...
................
"""
BUNDLE_PALETTE = [  # undyed hemp cloth
    (64, 44, 24), (140, 104, 64), (184, 146, 96), (214, 184, 132), (240, 220, 176),
]

# A rucksack: a carrying loop, a flap, a pocket.
RUCKSACK = """
................
......####......
.....#....#.....
...##########...
..############..
..############..
..############..
..############..
..############..
..############..
..############..
..############..
..############..
..############..
...##########...
................
"""
RUCKSACK_PALETTE = [  # tanned leather, a step darker than the bundle
    (48, 28, 16), (110, 66, 36), (150, 96, 54), (186, 130, 78), (222, 178, 120),
]

# Three dressed steps going up to the right: the way from stone to iron.
PATH = """
................
................
..........#####.
..........#####.
..........#####.
.......########.
.......########.
.......########.
....###########.
....###########.
....###########.
.##############.
.##############.
.##############.
................
................
"""
PATH_PALETTE = [  # the interface's own dressed stone
    (40, 38, 36), (100, 96, 90), (140, 134, 124), (176, 170, 158), (214, 208, 196),
]


# ---- the other four meters: stamina, air, rest, warmth ----
#
# **Pictures for the four that were still five-cell stamps** -- "сделай
# текстуры для всех иконок что нету (есть у жажды и еды)". Same recipe and
# same hand as the stomach and the drop, so the six meters read as one set.

# Stamina: a bolt. Two straight strokes offset by a step, wide enough at
# twelve pixels to stay a bolt and not a crack.
BOLT = """
................
.........#####..
........#####...
.......#####....
......#####.....
.....#####......
....##########..
...##########...
.......#####....
......#####.....
.....#####......
....#####.......
...####.........
..###...........
..#.............
................
"""
BOLT_PALETTE = [  # amber: the stamina strip's own colour, lit
    (92, 56, 8), (186, 128, 22), (226, 172, 40), (246, 210, 92), (255, 244, 196),
]

# Air: a big bubble and a small one leaving it, both round.
BUBBLES = """
................
.........###....
........#####...
........#####...
.........###....
................
..######........
.########.......
##########......
##########......
##########......
##########......
##########......
.########.......
..######........
................
"""
BUBBLE_PALETTE = [  # pale water: the drop's palette, a breath lighter
    (30, 70, 110), (88, 150, 196), (136, 192, 228), (190, 226, 246), (250, 254, 255),
]

# Rest: a crescent moon, the horns to the right.
MOON = """
................
.....#####......
...######.......
..######........
.######.........
.#####..........
.#####..........
.#####..........
.#####..........
.######.........
.#######........
..########..##..
...###########..
.....#######....
................
................
"""
MOON_PALETTE = [  # the moon's cold straw, not the stamina's amber
    (60, 58, 84), (150, 148, 170), (196, 194, 200), (228, 226, 214), (255, 252, 236),
]

# Warmth: a thermometer -- a glass tube, a bulb, the red rising in it.
THERMOMETER = """
................
.......##.......
......####......
......####......
......####......
......####......
......####......
......####......
......####......
......####......
.....######.....
....########....
....########....
....########....
.....######.....
......####......
"""
GLASS_PALETTE = [
    (52, 56, 64), (150, 160, 170), (196, 204, 210), (226, 232, 236), (252, 254, 255),
]
MERCURY = [(110, 18, 16), (186, 40, 30), (222, 72, 52)]


def bolt():
    return shade(from_art(BOLT), BOLT_PALETTE, [(10, 2), (11, 2)])


def bubbles():
    return shade(from_art(BUBBLES), BUBBLE_PALETTE, [(2, 8), (3, 8)])


def moon():
    return shade(from_art(MOON), MOON_PALETTE, [(4, 3), (5, 3)])


def thermometer():
    im = shade(from_art(THERMOMETER), GLASS_PALETTE, [(7, 3), (7, 4)])
    # The red: the bulb's inside and a column up the tube's middle, lit on
    # its left as everything else is. Straight runs, no dots.
    for y in range(11, 14):
        for x in range(5, 11):
            im.putpixel((x, y), MERCURY[2 if x < 7 else 1] + (255,))
    for x in range(6, 10):
        im.putpixel((x, 14), MERCURY[0] + (255,))
    for y in range(6, 11):
        im.putpixel((7, y), MERCURY[2] + (255,))
        im.putpixel((8, y), MERCURY[1] + (255,))
    # The scale: three ticks off the glass's right side, in the outline's tone.
    for y in (3, 5, 7):
        im.putpixel((10, y), GLASS_PALETTE[0] + (255,))
    return im


def body():
    return shade(from_art(BODY), BODY_PALETTE, [(6, 2), (7, 2)])


def bundle():
    im = shade(from_art(BUNDLE), BUNDLE_PALETTE, [(4, 8), (5, 8)])
    # The cord round the neck, in the outline's tone: two straight runs.
    for x in range(5, 11):
        im.putpixel((x, 5), BUNDLE_PALETTE[0] + (255,))
    return im


def rucksack():
    im = shade(from_art(RUCKSACK), RUCKSACK_PALETTE, [(4, 4), (5, 4)])
    dark = RUCKSACK_PALETTE[0] + (255,)
    # The flap's edge across the bag, and the pocket under it: straight
    # cuts in the outline's tone, the way a stitched seam reads at size.
    for x in range(3, 13):
        im.putpixel((x, 8), dark)
    for x in range(5, 11):
        im.putpixel((x, 10), dark)
        im.putpixel((x, 13), dark)
    for y in range(10, 14):
        im.putpixel((5, y), dark)
        im.putpixel((10, y), dark)
    # A buckle on the flap, two pixels of the glint.
    for x in (7, 8):
        im.putpixel((x, 9), RUCKSACK_PALETTE[4] + (255,))
    return im


def steps():
    im = shade(from_art(PATH), PATH_PALETTE, [(11, 3), (12, 3)])
    # Each tread's lit nose, so the steps read as steps and not as a
    # bar chart.
    light = PATH_PALETTE[3] + (255,)
    for x0, x1, y in ((11, 14, 3), (8, 14, 6), (5, 14, 9), (2, 14, 12)):
        for x in range(x0, x1):
            im.putpixel((x, y), light)
    return im


def drop_mask():
    """A circle at the bottom and a cone to a point at the top, the
    tangents of the one meeting the sides of the other."""
    cx, cy, r = 7.5, 10.0, 5.6
    tip = (7.5, 0.6)
    mask = [[False] * N for _ in range(N)]
    for y in range(N):
        for x in range(N):
            px, py = x + 0.5, y + 0.5
            in_circle = (px - cx) ** 2 + (py - cy) ** 2 <= r * r
            # The cone: half-width growing from the tip to the circle's
            # radius at the circle's centre line, narrower near the tip.
            t = (py - tip[1]) / (cy - tip[1])
            in_cone = 0.0 <= t <= 1.0 and abs(px - cx) <= r * t ** 0.85
            mask[y][x] = in_circle or in_cone
    return mask


def from_art(art):
    rows = [r for r in art.split() if r]
    assert len(rows) == N and all(len(r) == N for r in rows), "a mark is sixteen by sixteen"
    return [[c == "#" for c in r] for r in rows]


def shade(mask, palette, glint):
    inside = [(x, y) for y in range(N) for x in range(N) if mask[y][x]]
    xs = [x for x, _ in inside]
    ys = [y for _, y in inside]
    cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
    rx, ry = (max(xs) - min(xs)) / 2 + 0.5, (max(ys) - min(ys)) / 2 + 0.5

    def outside(x, y):
        return not (0 <= x < N and 0 <= y < N and mask[y][x])

    # How deep a pixel is: steps to the nearest outside pixel, up to three.
    def depth(x, y):
        for d in range(1, 4):
            for dy in range(-d, d + 1):
                for dx in range(-d, d + 1):
                    if max(abs(dx), abs(dy)) == d and outside(x + dx, y + dy):
                        return d
        return 4

    im = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    for x, y in inside:
        if any(outside(x + dx, y + dy) for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
            colour = palette[0]
        else:
            nz = min(depth(x, y) / 3.0, 1.0)
            light = 0.55 * nz - 0.35 * (x - cx) / rx - 0.45 * (y - cy) / ry
            # The bottom rim, a step darker whatever the light says.
            if outside(x, y + 2):
                light -= 0.35
            step = 1 if light < 0.15 else 2 if light < 0.55 else 3
            colour = palette[step]
        im.putpixel((x, y), colour + (255,))
    for x, y in glint:
        assert mask[y][x], f"the glint at {(x, y)} is off the picture"
        im.putpixel((x, y), palette[4] + (255,))
    return im


def stomach():
    im = shade(from_art(STOMACH), STOMACH_PALETTE, [(4, 7), (5, 6)])
    # One fold of the lining along the bag, in the dark tone: two straight
    # steps, not a curve. Without it the bag at twelve pixels was a pink
    # potato with a stalk; the fold is what says "organ".
    for x, y in [(4, 11), (5, 11), (6, 10), (7, 10), (8, 10)]:
        im.putpixel((x, y), STOMACH_PALETTE[1] + (255,))
    return im


def drop():
    return shade(drop_mask(), DROP_PALETTE, [(5, 8), (5, 9)])


def heart():
    return shade(from_art(HEART), HEART_PALETTE, [(3, 3), (4, 3)])


def sheet(path):
    """Both at 8x, and both at twelve pixels over the gauge panel's dark --
    the size a desktop's HUD draws them -- each pixel the average of the
    texels under it, which is roughly what the mip chain gives."""
    pictures = [stomach(), drop(), heart(), bolt(), bubbles(), moon(), thermometer(), body(), bundle(), rucksack(), steps()]
    big = Image.new("RGBA", (N * 8 * len(pictures) + 8 * len(pictures) + 8, N * 8 + 16 + 40), (52, 46, 40, 255))
    for i, p in enumerate(pictures):
        big.alpha_composite(p.resize((N * 8, N * 8), Image.NEAREST), (8 + i * (N * 8 + 8), 8))
        for k, size in enumerate((12, 18, 24)):
            small = p.resize((size, size), Image.BOX)
            big.alpha_composite(small, (8 + i * (N * 8 + 8) + k * 30, N * 8 + 14))
    big.save(path)


if __name__ == "__main__":
    if "--sheet" in sys.argv:
        sheet(sys.argv[sys.argv.index("--sheet") + 1])
    else:
        stomach().save(OUT / "stomach.png")
        drop().save(OUT / "drop.png")
        heart().save(OUT / "heart.png")
        for name, draw in (("stamina", bolt), ("air", bubbles), ("rest", moon), ("warmth", thermometer)):
            draw().save(OUT / (name + ".png"))
        for name, draw in (("tab_body", body), ("tab_bundle", bundle), ("tab_rucksack", rucksack), ("tab_path", steps)):
            draw().save(OUT / (name + ".png"))
        print("wrote the seven vital marks and the four tab marks to", OUT)
