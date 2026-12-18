"""Draws the six prints a foot leaves in soft ground, and their normal maps.

    python tools/textures/draw_tracks.py                 # writes assets/textures/tracks/<shape>.png and <shape>_normal.png
    python tools/textures/draw_tracks.py --sheet out.png # every print lit from the upper left at 8x, for looking at

The shapes are `primitive_shared::tracks::Shape`, in its order: a bare foot,
a shod one, a horse's hoof, a split hoof, a paw and a bird's foot. Each is
drawn as a **left** foot with its toe at the top of the picture; the game
mirrors it for a right foot and turns it the way the animal was going
(`engine::tracks`).

**What the two pictures are, and why neither is a colour.** A print has no
colour of its own: it is the snow, or the sand, or the mud, pressed down. So
the game *multiplies* the ground already drawn by what these say
(`fs_track` in shader.wgsl), and the ground's own light, shadow and fog come
with it for nothing.

* `<shape>.png` is the **shade**: how much darker or lighter the ground is
  where the foot went, as a grey -- darker down the walls, a little lighter
  on the packed floor, a touch lighter on the lip of pushed-up snow round the
  edge. Grey 188 is "no change" (see NEUTRAL below), so the picture outside
  the print is that flat grey and the square it is drawn on is never seen.
* `<shape>_normal.png` is the **tilt** of the ground at every texel, x in red
  and y in green, so the sun catches the wall that faces it and leaves the
  other in shade -- which is what makes a print read as a hollow and not as
  a stain. Blue is the upward part, written for whoever opens the file; the
  shader works it out from the other two.

**Both are written so that the card reads back what is meant.** The atlas is
sRGB, so a byte is decoded through the sRGB curve before the shader sees it.
A value meant to be read as `v` is written as `encode(v)`, and "no change"
is the byte 188, whose decoded value the shader names as `TRACK_NEUTRAL`.
Written straight, a normal pointing up would decode as tilted and every
print would carry a lit square round it.

**How a print is made: shapes, a depth, a slope.** Each foot is a few
ellipses and strokes laid on a fine grid (four samples a texel), each with
the depth that part of the foot sinks to -- a hoof's wall deeper than its
sole, a shoe's tread shallower than the sole round it. The depth is softened
by a pixel so the walls slope, a lip is raised round the outside where the
displaced snow went, and the slope of all that is the normal map. Shapes and
not ASCII masks, because a normal map is the slope of the surface and a mask
has none: every wall would be one texel of cliff.
"""
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent.parent
OUT = ROOT / "assets" / "textures" / "tracks"
N = 16
FINE = 4
G = N * FINE


def srgb_encode(v):
    v = np.clip(v, 0.0, 1.0)
    return np.where(v <= 0.0031308, v * 12.92, 1.055 * np.power(v, 1.0 / 2.4) - 0.055)


def srgb_decode(b):
    c = b / 255.0
    return np.where(c <= 0.04045, c / 12.92, np.power((c + 0.055) / 1.055, 2.4))


NEUTRAL_BYTE = 188
NEUTRAL = float(srgb_decode(np.array(NEUTRAL_BYTE)))


def grid():
    """Sample centres of the fine grid, in texels of the 16x16 picture."""
    c = (np.arange(G) + 0.5) / FINE
    return np.meshgrid(c, c)  # x right, y down


X, Y = grid()


def ellipse(cx, cy, rx, ry, turn=0.0, narrow_top=0.0):
    """Inside an ellipse, softly: 1 well inside, 0 outside, a sample's ramp
    at the edge. `narrow_top` pinches the top half toward a point -- a split
    hoof's toe."""
    a = math.radians(turn)
    dx, dy = X - cx, Y - cy
    u = dx * math.cos(a) + dy * math.sin(a)
    v = -dx * math.sin(a) + dy * math.cos(a)
    t = np.clip((v / ry + 1.0) / 2.0, 0.0, 1.0)  # 0 at the top, 1 at the bottom
    rx_here = rx * (1.0 - narrow_top * (1.0 - t))
    d = np.sqrt((u / np.maximum(rx_here, 1e-3)) ** 2 + (v / ry) ** 2)
    return np.clip((1.0 - d) * min(rx, ry) * FINE * 0.5 + 0.5, 0.0, 1.0)


def stroke(x0, y0, x1, y1, width, taper=0.0):
    """Inside a stroke from (x0, y0) to (x1, y1), `width` across, thinning by
    `taper` toward its far end -- a bird's toe."""
    px, py = X - x0, Y - y0
    ex, ey = x1 - x0, y1 - y0
    length2 = ex * ex + ey * ey
    t = np.clip((px * ex + py * ey) / length2, 0.0, 1.0)
    d = np.hypot(px - t * ex, py - t * ey)
    half = width / 2.0 * (1.0 - taper * t)
    return np.clip((half - d) * FINE + 0.5, 0.0, 1.0)


def blur(a, radius):
    """A box blur repeated, which is near enough a Gaussian; `radius` in fine
    samples."""
    out = a.copy()
    r = max(1, int(radius))
    for _ in range(3):
        padded = np.pad(out, r, mode="edge")
        acc = np.zeros_like(out)
        for dy in range(-r, r + 1):
            for dx in range(-r, r + 1):
                acc += padded[r + dy : r + dy + G, r + dx : r + dx + G]
        out = acc / (2 * r + 1) ** 2
    return out


def union(*parts):
    """Each part is (coverage, depth): the deepest part wins where they meet."""
    depth = np.zeros((G, G))
    for coverage, d in parts:
        depth = np.maximum(depth, coverage * d)
    return depth


# ---- the six feet, as a left foot, toe up ----


def bare():
    return union(
        (ellipse(8.4, 12.5, 2.3, 2.4), 1.0),  # heel
        # The outside of the arch, heel to ball in one band: a foot's outer
        # edge is straight, and only the inside curves up off the ground.
        (stroke(7.6, 12.0, 7.2, 6.8, 3.2), 1.0),
        (ellipse(8.6, 6.3, 3.0, 1.9, turn=-8), 1.0),  # ball
        (ellipse(10.4, 3.2, 1.25, 1.45), 0.95),  # big toe
        (ellipse(8.4, 2.9, 0.85, 0.95), 0.85),
        (ellipse(6.9, 3.3, 0.75, 0.85), 0.8),
        (ellipse(5.7, 4.0, 0.7, 0.75), 0.75),
        (ellipse(4.8, 5.0, 0.65, 0.7), 0.7),
    )


def shod():
    sole = union(
        (ellipse(8.0, 5.2, 3.2, 3.9), 1.0),
        (ellipse(7.7, 9.4, 2.5, 2.6), 0.95),
        (ellipse(8.0, 12.7, 2.6, 2.3), 1.0),
    )
    # The tread: shallow ridges across the forefoot and the heel, where a
    # sole's stitched layers or a wrap's turns of cloth stand proud.
    ridges = np.zeros((G, G))
    for y in (3.6, 5.4, 7.2, 12.0, 13.6):
        ridges = np.maximum(ridges, stroke(3.0, y, 13.0, y - 0.4, 0.55))
    return sole * (1.0 - 0.35 * ridges)


def hoof():
    outer = ellipse(8.0, 8.4, 6.2, 6.6)
    sole = ellipse(8.0, 8.9, 4.6, 5.0)
    # The frog: a wedge from the heel toward the middle, standing deeper.
    frog = np.maximum(stroke(8.0, 14.0, 8.0, 7.6, 3.2, taper=0.85), 0.0)
    heel_gap = ellipse(8.0, 15.6, 2.4, 2.2)
    depth = outer * 1.0
    depth = np.where(sole > 0.5, 0.62 + 0.38 * (1.0 - sole), depth)
    depth = np.maximum(depth, frog * 0.9 * sole)
    return depth * (1.0 - heel_gap)


def cloven():
    return union(
        (ellipse(5.9, 8.8, 2.4, 5.7, turn=-7, narrow_top=0.5), 1.0),
        (ellipse(10.1, 8.8, 2.4, 5.7, turn=7, narrow_top=0.5), 1.0),
    )


def paw():
    return union(
        # The heel pad, three lobes along its back edge.
        (ellipse(8.0, 11.7, 3.0, 2.2), 1.0),
        (ellipse(6.3, 12.8, 1.4, 1.2), 1.0),
        (ellipse(9.7, 12.8, 1.4, 1.2), 1.0),
        # Four toes, the middle two forward, each its own hollow.
        (ellipse(4.1, 7.6, 1.05, 1.35, turn=-20), 0.9),
        (ellipse(6.6, 4.4, 1.05, 1.4, turn=-6), 0.95),
        (ellipse(9.4, 4.4, 1.05, 1.4, turn=6), 0.95),
        (ellipse(11.9, 7.6, 1.05, 1.35, turn=20), 0.9),
        # The claws of the middle two: a dog does not draw them in.
        (stroke(6.4, 2.5, 6.2, 1.0, 0.6, taper=0.5), 0.7),
        (stroke(9.6, 2.5, 9.8, 1.0, 0.6, taper=0.5), 0.7),
    )


def claw():
    heel = (8.0, 10.6)
    return union(
        (stroke(*heel, 3.6, 2.6, 1.15, taper=0.55), 1.0),
        (stroke(*heel, 8.0, 1.3, 1.2, taper=0.55), 1.0),
        (stroke(*heel, 12.4, 2.6, 1.15, taper=0.55), 1.0),
        (stroke(*heel, 8.3, 14.8, 0.95, taper=0.6), 0.85),
        (ellipse(*heel, 1.2, 1.2), 1.0),
    )


SHAPES = [("bare", bare), ("shod", shod), ("hoof", hoof), ("cloven", cloven), ("paw", paw), ("claw", claw)]


def surface(depth):
    """The height of the ground, fine: the print pressed in with sloping
    walls, and a lip of what it pushed aside raised round it."""
    pressed = blur(depth, 2)
    around = blur(depth, 7)
    lip = np.clip(around - pressed, 0.0, None)
    # How shut in each point of the floor is: next to a wall a hollow sees
    # less of the sky than in its middle, so its floor is darkest at the foot
    # of the walls -- the dark edge and the lighter floor the owner asked for.
    shut_in = pressed * np.clip(1.0 - blur(depth, 6), 0.0, 1.0)
    return -pressed + 0.35 * lip, pressed, lip, shut_in


def down(a):
    return a.reshape(N, FINE, N, FINE).mean(axis=(1, 3))


def maps(depth):
    height, pressed, lip, shut_in = surface(depth)
    # Slope in height units a texel; a print is about a fifth of its length
    # deep, so a full depth of 1 over the picture's 16 texels stands for
    # about three texels of real depth.
    steep = 4.0
    gy, gx = np.gradient(height * steep * FINE)
    nx, ny, nz = -gx, -gy, np.ones_like(gx)
    length = np.sqrt(nx * nx + ny * ny + nz * nz)
    nx, ny, nz = nx / length, ny / length, nz / length
    nx, ny, nz = down(nx), down(ny), down(nz)
    length = np.sqrt(nx * nx + ny * ny + nz * nz)
    nx, ny, nz = nx / length, ny / length, nz / length
    # The shade: the floor packed a little lighter, the walls dark, the lip a
    # touch lighter -- "тёмный край, светлое дно".
    slope = np.clip(np.sqrt(down(gx) ** 2 + down(gy) ** 2) / 1.6, 0.0, 1.0)
    floor = np.clip(down(pressed) * 1.4 - 0.4, 0.0, 1.0) * (1.0 - slope)
    # The whole hollow a little under the snow round it, so a print reads as
    # a shape and not as an outline, and its walls and the foot of them
    # darker again -- the floor in the middle is still the lightest part of
    # it.
    inside = np.clip(down(pressed) * 1.6 - 0.3, 0.0, 1.0)
    shade = (
        1.0
        + 0.04 * floor
        - 0.10 * inside
        - 0.36 * slope
        - 0.40 * down(shut_in)
        + 0.04 * np.clip(down(lip) * 3.0, 0.0, 1.0)
    )
    # **In steps, as every picture in the game is shaded** (the pixel
    # textures' rule): a smooth ramp at sixteen texels reads as a smudge next
    # to ground drawn in four or five tones. A tenth a step, and
    # "no change" stays exactly one.
    shade = 1.0 + np.round((shade - 1.0) / 0.1) * 0.1
    return shade, (nx, ny, nz)


def to_bytes(linear):
    return np.round(srgb_encode(linear) * 255.0).astype(np.uint8)


def pictures(depth):
    shade, (nx, ny, nz) = maps(depth)
    s = to_bytes(np.clip(shade * NEUTRAL, 0.0, 1.0))
    # "No change" exactly where nothing happened, so the square is invisible.
    s = np.where(np.abs(shade - 1.0) < 0.004, NEUTRAL_BYTE, s)
    shade_img = np.dstack([s, s, s, np.full_like(s, 255)])
    r = to_bytes(np.clip(NEUTRAL + nx / 2.0, 0.0, 1.0))
    g = to_bytes(np.clip(NEUTRAL + ny / 2.0, 0.0, 1.0))
    flat = (np.abs(nx) < 0.004) & (np.abs(ny) < 0.004)
    r = np.where(flat, NEUTRAL_BYTE, r)
    g = np.where(flat, NEUTRAL_BYTE, g)
    b = to_bytes(nz * 0.5 + 0.5)
    normal_img = np.dstack([r, g, b, np.full_like(r, 255)])
    return Image.fromarray(shade_img, "RGBA"), Image.fromarray(normal_img, "RGBA")


def save(img, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path)


def lit(shade_img, normal_img, ground=(226, 230, 238), sun=(-0.5, -0.6, 0.62)):
    """What the shader does with the two, roughly: the ground times the
    shade, lit by a sun from the upper left. For the sheet only."""
    s = srgb_decode(np.asarray(shade_img)[:, :, 0].astype(float)) / NEUTRAL
    n = np.asarray(normal_img).astype(float)
    nx = (srgb_decode(n[:, :, 0]) - NEUTRAL) * 2.0
    ny = (srgb_decode(n[:, :, 1]) - NEUTRAL) * 2.0
    nz = np.sqrt(np.clip(1.0 - nx * nx - ny * ny, 0.0, 1.0))
    l = np.array(sun) / np.linalg.norm(sun)
    lam = np.clip(nx * l[0] + ny * l[1] + nz * l[2], 0.0, 1.0)
    flat = l[2]
    light = (0.35 + 0.65 * lam) / (0.35 + 0.65 * flat)
    base = srgb_decode(np.array(ground, dtype=float))
    out = base[None, None, :] * (s * light)[:, :, None]
    return Image.fromarray(to_bytes(out), "RGB")


def main():
    sheet_path = None
    if "--sheet" in sys.argv:
        sheet_path = Path(sys.argv[sys.argv.index("--sheet") + 1])
    made = []
    for name, draw in SHAPES:
        shade_img, normal_img = pictures(draw())
        save(shade_img, OUT / f"{name}.png")
        save(normal_img, OUT / f"{name}_normal.png")
        made.append((shade_img, normal_img))
    if sheet_path:
        scale = 8
        sheet = Image.new("RGB", (len(made) * (N * scale + 8), 3 * (N * scale + 8)), (40, 40, 40))
        for i, (shade_img, normal_img) in enumerate(made):
            x = i * (N * scale + 8)
            for row, img in enumerate([lit(shade_img, normal_img), lit(shade_img, normal_img, ground=(214, 190, 140)), normal_img.convert("RGB")]):
                sheet.paste(img.resize((N * scale, N * scale), Image.NEAREST), (x, row * (N * scale + 8)))
        sheet.save(sheet_path)


if __name__ == "__main__":
    main()
