#!/usr/bin/env python3
"""Draws the interface's own pictures: assets/textures/ui/*.png.

Every one of these is a *multiplier*, not a colour. The shader does
sampled.rgb * tint.rgb, the tint is the theme's surface colour, and a
texel of 1.0 leaves that colour exactly where it was. So the picture
carries the light, the shade and the stitching; the theme carries the
material. One skin then serves the stone screens and the menu's dark
one, which is what the game already promises ("one interface in two
lights"), and a picture that had its own colour would break that
promise the moment the menu opened.

Mid grey is 1.0 and the range runs to 2.5, because the tint is
multiplied by SKIN_GAIN = 2.5 on its way in (see widgets::SKIN_GAIN):
a byte of 255 can only ever darken a colour, and a bevel needs a
highlight as much as it needs a shadow. Two and a half is not a round
number picked for looks -- it is what the bevel this skin replaces
already was, `Theme::STONE.light / .panel` = 2.11, with a little room
over it.
"""

import math
import os
import random
import io
import time
from PIL import Image

N = 32
GAIN = 2.5
# `UI_SKIN_OUT` writes somewhere else: the style comparison draws all
# three variants into a scratch folder, and only the chosen one is ever
# written over the game's own pictures (see VARIANTS at the bottom).
OUT = os.environ.get("UI_SKIN_OUT") or os.path.join(
    os.path.dirname(os.path.abspath(__file__)), os.pardir, "assets", "textures", "ui")

# One texel of the skin is one font pixel on the screen (widgets::PIXEL),
# so the border, the stitching and the letters are all drawn at the same
# size. The numbers below are in texels.


def enc(m):
    """A multiplier 0..2 as the sRGB byte the array stores.

    The array is Rgba8UnormSrgb, so the card undoes the transfer curve
    before the shader ever sees the value: what has to be linear is the
    multiplier, not the byte. Encoding here rather than writing m*127
    straight out is the difference between a bevel that is one stop
    brighter and one that is barely visible.
    """
    l = max(0.0, min(1.0, m / GAIN))
    s = 12.92 * l if l <= 0.0031308 else 1.055 * (l ** (1 / 2.4)) - 0.055
    return int(round(s * 255))


def blank(v=1.0):
    return [[v] * N for _ in range(N)]


def save(m, a, name):
    im = Image.new("RGBA", (N, N))
    for y in range(N):
        for x in range(N):
            v = enc(m[y][x])
            im.putpixel((x, y), (v, v, v, int(round(255 * a[y][x]))))
    buf = io.BytesIO()
    im.save(buf, "PNG", optimize=True)
    path = os.path.join(OUT, name)
    for _ in range(20):
        try:
            with open(path, "wb") as f:
                f.write(buf.getvalue())
            return im
        except OSError:
            time.sleep(1)
    raise SystemExit("could not write " + path)


def vnoise(rng, cells, n):
    """Smooth value noise 0..1 that tiles over n (cells must divide n)."""
    g = [[rng.random() for _ in range(cells)] for _ in range(cells)]
    o = [[0.0] * n for _ in range(n)]
    for y in range(n):
        for x in range(n):
            fx, fy = x * cells / n, y * cells / n
            x0, y0 = int(fx) % cells, int(fy) % cells
            tx, ty = fx - int(fx), fy - int(fy)
            tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
            a = g[y0][x0] * (1 - tx) + g[y0][(x0 + 1) % cells] * tx
            b = g[(y0 + 1) % cells][x0] * (1 - tx) + g[(y0 + 1) % cells][(x0 + 1) % cells] * tx
            o[y][x] = a * (1 - ty) + b * ty
    return o


def depths(x, y):
    """How far a texel is from each edge, and from the nearest one."""
    t, l, b, r = y, x, N - 1 - y, N - 1 - x
    return t, l, b, r, min(t, l, b, r)


def lit_side(x, y):
    """True where the nearest edge is the top or the left.

    Light falls from the upper left in this interface -- the bevel on
    every slab and well already says so -- and a picture that lit the
    other two sides would read as a hole where a slab is meant to be.
    """
    t, l, b, r, d = depths(x, y)
    return d == t or d == l


def grain(seed, period, amount):
    """Fine grain, 1.0 in the mean, with nothing in it bigger than a texel
    or two -- the surface of a hide, and the whole of what may repeat.

    **This is the answer to "пятна повторяющиеся".** The middle of a
    panel is one small picture laid down over and over (see
    widgets::FIELD_TILE), and whatever in it is big enough to be *seen*
    is seen again every tile: the first cut of this skin had smooth value
    noise four cells across and a scatter of darker "pores" in it, and a
    pore two texels wide in a sixteen-texel tile is a grid of identical
    blotches marching across the pack -- which is exactly what the
    player described. The eye finds a repeat by finding a *feature*
    twice; a field with no feature has no repeat to find.

    So: independent texels, with everything a 5x5 neighbourhood has in
    common subtracted (a high-pass), and nothing else. What is left is
    grain at the size of one texel and no blotch at any size above it --
    `a_surfaces_grain_has_no_blotch_to_repeat_and_is_not_a_flat_fill`
    in widgets.rs measures both halves of that on the pictures this
    writes. `amount` is the standard deviation of the multiplier: a
    couple of percent, which is the step of one sRGB byte or two, and is
    what a hide looks like from arm's length rather than a flat fill.

    Rejected, and written down so nobody tries them again:

    * **Stretching the middle instead of tiling it.** Sixteen texels
      across a panel two units wide are sixteen blocks a sixth of the
      screen apart -- a pixel game drawing its leather in pixels eight
      times the size of its letters' pixels.
    * **A big middle that does not repeat.** Every layer in the array is
      32 texels square (it is the blocks' array), so a field that never
      repeats across a whole panel is a few dozen layers, or a second
      texture and a second binding in a pipeline the GLES split already
      has to rewrite. Both to hide a repeat that fine grain does not have.
    * **Grain tied to the screen's pixels.** The shader would sample by
      fragment position, the snapshot harness would have to learn it,
      and a screen pixel on the phone this is for is a fifth of a font
      pixel: at 446 ppi that grain is invisible, and the panel is a flat
      fill after all.
    """
    rng = random.Random(seed)
    r = [[rng.random() for _ in range(period)] for _ in range(period)]
    hp = [[0.0] * period for _ in range(period)]
    for y in range(period):
        for x in range(period):
            around = sum(r[(y + j) % period][(x + i) % period] for j in range(-2, 3) for i in range(-2, 3)) / 25.0
            hp[y][x] = r[y][x] - around
    mean = sum(sum(row) for row in hp) / (period * period)
    sd = math.sqrt(sum((v - mean) ** 2 for row in hp for v in row) / (period * period)) or 1.0
    return [[1.0 + max(-2.0, min(2.0, (hp[y % period][x % period] - mean) / sd)) * amount for x in range(N)] for y in range(N)]


def field(rng, seed_cells, amount, period):
    """A tileable grain, 1.0 in the mean.

    `period` is the run the picture has to repeat over: the middle of a
    nine-slice is tiled across a panel, so a grain that does not close
    on itself draws a seam every tile. See widgets::Skin::nine.
    """
    v = vnoise(rng, seed_cells, period)
    return [[1.0 + (v[y % period][x % period] - 0.5) * 2.0 * amount for x in range(N)] for y in range(N)]


# ---------------------------------------------------------------- panel

def panel():
    """Tanned hide over a frame: a lip, a stitched channel, four rivets.

    Eight texels of border, which is what the stitching needs to be a
    row of stitches rather than a dotted line, and a middle of sixteen
    that tiles -- in `grain`, which see for why there are no pores any
    more.
    """
    hide = grain(7401, 16, 0.022)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            v = hide[y][x]
            if d == 0:
                v = 0.22            # the panel's own edge, against the world
            elif d == 1:
                v = 2.05 if lit else 0.40
            elif d == 2:
                v = 1.35 if lit else 0.72
            elif d in (4, 5):
                # The stitch channel. Two texels on, two off: a period
                # of four divides the sixteen-texel edge strip, so the
                # thread carries on across a tile boundary instead of
                # stuttering. The thread sits proud on its upper row and
                # shaded on its lower one, which is what makes it a
                # thread rather than a dash.
                along = x if (d == t or d == b) else y
                v = (1.80 if d == 4 else 1.20) if along % 4 < 2 else 0.52
            elif d == 6:
                v = 1.18 if lit else 0.84
            m[y][x] = v
    # Rivets in the corners, on the inner side of the stitching: a bright
    # head, a shadow under it, on a pad that lifts it off the hide.
    for cy in (4, N - 5):
        for cx in (4, N - 5):
            for y in range(cy - 2, cy + 3):
                for x in range(cx - 2, cx + 3):
                    dd = math.hypot(x - cx, y - cy)
                    if dd <= 1.2:
                        m[y][x] = 2.35
                    elif dd <= 2.1:
                        m[y][x] = 0.45 if (x >= cx and y >= cy) else 1.30
    return m, a


# ------------------------------------------------------------ hollows

def hollow(floor, lip_dark, lip_light, border, grain_amount, seed):
    """A well cut into the surface: dark where the lip shades it.

    The mean stays at 1.0 on purpose. Every contrast in this interface
    is measured against the theme's own numbers (`Theme::STONE`), and a
    skin whose mean is not neutral would make every one of those
    measurements a lie.
    """
    floor_grain = grain(seed, N - 2 * border, grain_amount)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            if d == 0:
                v = 0.92
            elif d == 1:
                v = lip_dark if lit else lip_light
            elif d == 2:
                v = (lip_dark + 1.0) / 2.0 if lit else (lip_light + 1.0) / 2.0
            else:
                v = floor * floor_grain[y][x]
            m[y][x] = v
    return m, a


# --------------------------------------------------------------- slots

def slot(floor, lip_dark, lip_light, seed):
    """One cell, drawn whole rather than sliced.

    A slot is always about square and always about the same size, so it
    is one quad with the whole picture on it -- five times cheaper than
    a nine-slice and, at this size, indistinguishable. `Painter::well`
    is what a *stretched* hollow goes through.
    """
    floor_grain = grain(seed, N, 0.020)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            if d == 0:
                v = 0.50            # the seam between one cell and the next
            elif d in (1, 2):
                v = lip_dark if lit else lip_light
            elif d == 3:
                v = 0.86
            else:
                # The floor, with a vignette: darker into the corners,
                # so a grid of these reads as forty holes rather than
                # forty tiles.
                dx = (x - 15.5) / 12.0
                dy = (y - 15.5) / 12.0
                v = floor * (1.0 - 0.13 * min(1.0, dx * dx + dy * dy))
                # **No scuffs.** There were -- a patch of darker floor
                # where things had been dropped in -- and the same patch
                # in the same place in forty cells side by side is not
                # wear, it is a pattern: the pack read as a wall of
                # identical smudges. Grain, and the vignette, which is
                # centred on the cell and so says "hole" rather than
                # "stamp".
                v *= floor_grain[y][x]
            m[y][x] = v
    return m, a


def slot_hover():
    """The glow under the pointer: an overlay, not a second cell.

    Alpha only where it adds something, so it can be laid over the plain
    cell without redrawing it. A second opaque picture would have to
    agree with the first one about where the lip is, and two pictures
    that have to agree are two pictures that stop agreeing.
    """
    m = blank()
    a = blank(0.0)
    for y in range(N):
        for x in range(N):
            _, _, _, _, d = depths(x, y)
            if d in (1, 2, 3):
                m[y][x] = 1.15 if d == 3 else 1.0
                a[y][x] = 0.50 if d == 3 else 0.30
            elif d > 3:
                m[y][x] = 1.0
                a[y][x] = 0.15
    return m, a


def slot_selected():
    """The chosen cell: a ring of thread round the inside of the lip.

    Drawn in the accent, which is the one colour in this game that is
    not grey, and only on the ring -- an amber wash over the whole cell
    would hide whatever is lying in it, which is the one thing the cell
    is for.
    """
    m = blank()
    a = blank(0.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            if d == 1:
                m[y][x] = 1.05
                a[y][x] = 0.95
            elif d == 2:
                m[y][x] = 0.80
                a[y][x] = 0.85
            elif d == 3:
                along = x if (d == t or d == b) else y
                m[y][x] = 1.00
                a[y][x] = 0.70 if along % 4 < 2 else 0.28
            elif d in (4, 5):
                m[y][x] = 0.85
                a[y][x] = 0.10
    return m, a


def slot_blocked():
    """A cell nothing may go in: hatched, not merely dimmed.

    Dimming is what a disabled button does, and a dimmed cell in a grid
    of cells reads as an empty one. Hatching reads as "not here" at a
    glance and survives whatever is drawn underneath.
    """
    m = blank()
    a = blank(0.0)
    for y in range(N):
        for x in range(N):
            _, _, _, _, d = depths(x, y)
            if d < 2:
                continue
            if (x + y) % 7 < 2:
                m[y][x] = 0.30
                a[y][x] = 0.55
            elif d >= 3:
                m[y][x] = 0.55
                a[y][x] = 0.22
    return m, a


# ------------------------------------------------------------- raised

def board(face, lip_light, lip_dark, seed, pressed=False, bottom_line=False, open_bottom=False,
          open_right=False, right_line=False):
    """A board standing proud of the panel: what a button is.

    `pressed` turns the bevel over. That is the whole of what a pressed
    button is -- the light moves to the other two sides -- and it is
    worth more than darkening the face, because a player can see it out
    of the corner of an eye.
    """
    rng = random.Random(seed)
    grain = field(rng, 4, 0.06, 20)
    # Straight streaks a row at a time, and most rows get none: a board
    # with a stripe on every row is a barcode, which is what the first
    # cut of this looked like.
    streak = [1.0 + (rng.uniform(-0.05, 0.05) if rng.random() < 0.45 else 0.0) for _ in range(20)]
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y) != pressed
            v = face * grain[y][x]
            # The grain runs across the board, the way a plank is sawn:
            # straight streaks a row at a time, never a wave. A sine in a
            # texture is the one thing the player has named twice ("what
            # is this wavy texture?"), and a board does not ripple.
            v *= streak[y % 20]
            if d == 0:
                v = 0.26 if not open_bottom or d != b else face
            elif d == 1:
                v = lip_light if lit else lip_dark
            elif d == 2:
                v = (lip_light + face) / 2.0 if lit else (lip_dark + face) / 2.0
            if bottom_line and b <= 1:
                v = 0.30
            # Open on the right: the edge the page is on carries on in
            # the board's own face, so the chosen tab and the page under
            # it read as one piece of hide folded out of the rail.
            if open_right and r <= 2 and r < min(t, b):
                v = face * grain[y][x] * streak[y % 20]
            if right_line and r <= 1:
                v = 0.30
            m[y][x] = v
    return m, a


def grip():
    """The scrollbar's thumb: a raised strap with three notches.

    Notches rather than a plain block, because a thumb with a grip on it
    reads as something to drag. The notches sit in the middle sixteen
    texels so that they tile with the strap when it is long.
    """
    m, a = board(1.05, 1.85, 0.48, 5511)
    for y in range(N):
        for x in range(N):
            if 6 <= x <= N - 7 and (y - 16) % 5 in (0, 1) and 12 <= y <= 21:
                m[y][x] *= 0.55 if (y - 16) % 5 == 0 else 1.45
    return m, a


def rule():
    """A hairline divider, drawn at a fixed height and stretched sideways.

    Every row is uniform, so stretching it along a panel cannot smear
    anything: the picture has no detail in the direction it is stretched.
    That is why this is one quad rather than a nine-slice.
    """
    m = blank()
    a = blank(0.0)
    for y in range(N):
        v, alpha = 1.0, 0.0
        if y in (14, 15):
            v, alpha = 0.34, 0.85
        elif y in (16, 17):
            v, alpha = 1.90, 0.55
        m[y] = [v] * N
        a[y] = [alpha] * N
    return m, a


def hide_pieces():
    """Variant one: tanned hide, a stitched channel, four rivets."""
    return {
        "panel.png": panel(),
        # A shallow tray: a group of slots stands in one, and it has to
        # read as a different *place* from the panel without reading as
        # a hole. See `Theme::tray`.
        "tray.png": hollow(1.0, 0.62, 1.45, 6, 0.020, 3101),
        "well.png": hollow(1.0, 0.36, 1.80, 6, 0.020, 3102),
        "slot.png": slot(1.0, 0.36, 1.78, 3201),
        "slot_hover.png": slot_hover(),
        "slot_selected.png": slot_selected(),
        "slot_blocked.png": slot_blocked(),
        "button.png": board(1.0, 1.95, 0.44, 4101),
        "button_hover.png": board(1.14, 2.20, 0.52, 4102),
        "button_down.png": board(0.82, 1.55, 0.38, 4103, pressed=True),
        "tab_on.png": board(1.10, 2.05, 0.46, 4201, open_bottom=True),
        "tab_off.png": board(0.86, 1.45, 0.40, 4202, bottom_line=True),
        # The rail's two, at the end of the list because the list is the
        # array's order (see widgets::Piece): the tab strip's pair, open
        # and shut on the right rather than at the bottom.
        "track.png": hollow(1.0, 0.44, 1.55, 6, 0.020, 3103),
        "grip.png": grip(),
        "rule.png": rule(),
        "rail_on.png": board(1.10, 2.05, 0.46, 4203, open_right=True),
        "rail_off.png": board(0.86, 1.45, 0.40, 4204, right_line=True),
    }


# ======================================================== variant two: wood
#
# Dark wood with a carved border and bone set into it. The *colour* is
# still the theme's (`Theme::WOOD`): what these pictures add is the grain
# that runs along a plank, the carving and the inlay, all as light and
# shade about 1.0.


def streaks(seed, period, amount):
    """Grain that runs along the rows: one multiplier a row, 1.0 in the mean.

    High-passed over five rows, for `grain`'s reason: a run of four dark
    rows is a stripe the eye finds again every tile, and the blotch test
    in widgets_tests.rs measures exactly a four-by-four patch. What is
    left is fine lines along the plank and no band wider than a texel or
    two.
    """
    rng = random.Random(seed)
    r = [rng.gauss(0.0, 1.0) for _ in range(period)]
    hp = [r[i] - sum(r[(i + j) % period] for j in range(-2, 3)) / 5.0 for i in range(period)]
    mean = sum(hp) / period
    sd = math.sqrt(sum((v - mean) ** 2 for v in hp) / period) or 1.0
    return [1.0 + max(-2.0, min(2.0, (v - mean) / sd)) * amount for v in hp]


def plank(seed, period, amount=0.016, along=0.030):
    """A tileable wood field: texel grain times row streaks."""
    g = grain(seed, period, amount)
    s = streaks(seed + 1, period, along)
    return [[g[y][x] * s[y % period] for x in range(N)] for y in range(N)]


def inlay(m, cx, cy, radius):
    """A diamond of bone pinned into the wood, with a dark gap round it.

    A diamond and not a disc: at seven texels a circle is an octagon with
    a lump on each side, and a diamond is exactly what a hand-cut piece
    of bone looks like at this size.
    """
    for y in range(cy - radius - 1, cy + radius + 2):
        for x in range(cx - radius - 1, cx + radius + 2):
            if not (0 <= x < N and 0 <= y < N):
                continue
            d = abs(x - cx) + abs(y - cy)
            if d <= radius - 1:
                # Lit on its upper-left facets, the way every bevel here is.
                m[y][x] = 2.40 if (x - cx) + (y - cy) < 0 else 2.05
            elif d == radius:
                m[y][x] = 0.38


def wood_panel():
    """A board of dark wood: a bead, a carved rope, bone at the corners."""
    wood = plank(7501, 16, 0.016, 0.022)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            v = wood[y][x]
            if d == 0:
                v = 0.20
            elif d == 1:
                v = 1.95 if lit else 0.42
            elif d == 2:
                v = 1.30 if lit else 0.72
            elif d == 3:
                v = 0.48            # the groove the rope is carved between
            elif d in (4, 5):
                # A twisted rope: a diagonal of period four, so it carries
                # on across a tile of the sixteen-texel edge strip. Four
                # steps of light round each twist read as a strand that
                # turns, where two would read as stitches -- which is the
                # other variant.
                along = x if (d == t or d == b) else y
                v = (2.05, 1.45, 0.82, 0.50)[(along + d) % 4]
            elif d == 6:
                v = 0.55
            elif d == 7:
                v = 1.18 if lit else 0.84
            m[y][x] = v
    for cy in (4, N - 5):
        for cx in (4, N - 5):
            inlay(m, cx, cy, 3)
    return m, a


def wood_hollow(lip_dark, lip_light, seed):
    """A hollow chiselled into the board: a steep lip and a planed floor."""
    floor = plank(seed, N - 12, 0.014, 0.017)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            if d == 0:
                v = 0.90
            elif d == 1:
                v = lip_dark if lit else lip_light
            elif d == 2:
                v = (lip_dark + 1.0) / 2.0 if lit else (lip_light + 1.0) / 2.0
            elif d == 3:
                # The chisel's last cut: a hairline of shade along the
                # foot of the wall, which is what says "carved" rather
                # than "pressed".
                v = 0.86 if lit else 1.06
            else:
                v = floor[y][x]
            m[y][x] = v
    return m, a


def wood_slot(seed):
    """A cell routed out of the board, with a lip of end grain."""
    floor = plank(seed, N, 0.014, 0.022)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            if d == 0:
                v = 0.46
            elif d in (1, 2):
                v = 0.36 if lit else 1.78
            elif d == 3:
                v = 0.84
            else:
                dx = (x - 15.5) / 12.0
                dy = (y - 15.5) / 12.0
                v = (1.0 - 0.13 * min(1.0, dx * dx + dy * dy)) * floor[y][x]
            m[y][x] = v
    return m, a


def wood_board(face, seed, pressed=False, bottom_line=False, open_bottom=False,
               open_right=False, right_line=False):
    """A button: a plank framed in a strip of bone.

    **The bone rim is the point of this variant for a thumb.** On a dark
    board a raised button is told from the panel by a bevel a texel
    wide, which at arm's length on a phone is nothing; a pale rim all
    the way round is a target that can be found without looking for it.
    """
    wood = plank(seed, 20, 0.016, 0.030)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y) != pressed
            v = face * wood[y][x]
            if d == 0:
                v = 0.24 if not (open_bottom and d == b) else v
            elif d == 1:
                v = 2.30 if lit else 1.50
            elif d == 2:
                v = 0.46
            elif d == 3:
                v = 1.55 * face if lit else 0.62 * face
            if bottom_line and b <= 1:
                v = 0.30
            if open_right and r <= 3 and r < min(t, b):
                v = face * wood[y][x]
            if right_line and r <= 1:
                v = 0.30
            m[y][x] = v
    return m, a


def wood_grip():
    m, a = wood_board(1.05, 5611)
    for y in range(N):
        for x in range(N):
            if 7 <= x <= N - 8 and 11 <= y <= 21 and (y - 11) % 5 in (0, 1):
                m[y][x] = 2.30 if (y - 11) % 5 == 0 else 0.45
    return m, a


def wood_rule():
    """A carved line with a bead of light under it."""
    m = blank()
    a = blank(0.0)
    for y in range(N):
        v, alpha = 1.0, 0.0
        if y == 14:
            v, alpha = 0.30, 0.90
        elif y == 15:
            v, alpha = 0.45, 0.80
        elif y in (16, 17):
            v, alpha = 2.10, 0.60
        m[y] = [v] * N
        a[y] = [alpha] * N
    return m, a


def wood_pieces():
    """Variant two: dark carved wood with bone set into it."""
    return {
        "panel.png": wood_panel(),
        "tray.png": wood_hollow(0.62, 1.45, 3501),
        "well.png": wood_hollow(0.34, 1.85, 3502),
        "slot.png": wood_slot(3601),
        "slot_hover.png": slot_hover(),
        "slot_selected.png": slot_selected(),
        "slot_blocked.png": slot_blocked(),
        "button.png": wood_board(1.0, 4501),
        "button_hover.png": wood_board(1.16, 4502),
        "button_down.png": wood_board(0.84, 4503, pressed=True),
        "tab_on.png": wood_board(1.10, 4601, open_bottom=True),
        "tab_off.png": wood_board(0.86, 4602, bottom_line=True),
        "track.png": wood_hollow(0.44, 1.55, 3503),
        "grip.png": wood_grip(),
        "rule.png": wood_rule(),
        "rail_on.png": wood_board(1.10, 4603, open_right=True),
        "rail_off.png": wood_board(0.86, 4604, right_line=True),
    }


# ====================================================== variant three: stone
#
# Dressed stone with a zigzag cut in relief, and fired clay for what is
# pressed. The theme (`Theme::CLAY`) gives the stone its grey and the
# buttons their terracotta; these pictures give the chips, the relief and
# the stamped dots a potter presses into a rim with a stick.


def chipped(rng, value, chance=0.16):
    """An edge texel knocked off now and then: stone is not cut by a lathe."""
    return 0.95 if rng.random() < chance else value


def stone_panel():
    rng = random.Random(7601)
    rock = grain(7601, 16, 0.030)
    m = blank()
    a = blank(1.0)
    # The zigzag: a ridge three rows deep with a period of four, which
    # divides the sixteen-texel edge strip so the line closes on itself
    # across a tile.
    ridge = (0, 1, 2, 1)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            v = rock[y][x]
            if d == 0:
                v = 0.20
            elif d == 1:
                v = chipped(rng, 1.90 if lit else 0.45)
            elif d == 2:
                v = 1.25 if lit else 0.74
            elif d == 3:
                v = 0.55
            elif d in (4, 5, 6):
                along = x if (d == t or d == b) else y
                # Rows counted inward, so the zigzag points the same way
                # on all four sides.
                row = d - 4
                line = ridge[along % 4]
                if row == line:
                    v = 1.85
                elif row == line + 1:
                    v = 0.55
                else:
                    v = 0.92
            elif d == 7:
                v = 0.60 if lit else 1.15
            m[y][x] = v
    # A round boss in each corner: the stone left standing where the
    # mason cut round it.
    for cy in (4, N - 5):
        for cx in (4, N - 5):
            for y in range(cy - 3, cy + 4):
                for x in range(cx - 3, cx + 4):
                    dd = math.hypot(x - cx, y - cy)
                    if dd <= 1.3:
                        m[y][x] = 2.15
                    elif dd <= 2.6:
                        m[y][x] = 1.55 if (x - cx) + (y - cy) < 0 else 0.48
                    elif dd <= 3.2:
                        m[y][x] = 0.42
    return m, a


def stone_hollow(lip_dark, lip_light, seed):
    rng = random.Random(seed)
    floor = grain(seed, N - 12, 0.026)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            if d == 0:
                v = 0.88
            elif d == 1:
                v = chipped(rng, lip_dark if lit else lip_light, 0.10)
            elif d == 2:
                v = (lip_dark + 1.0) / 2.0 if lit else (lip_light + 1.0) / 2.0
            else:
                v = floor[y][x]
            m[y][x] = v
    return m, a


def stone_slot(seed):
    """A square hole with a chamfer: three steps from lip to floor."""
    floor = grain(seed, N, 0.024)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y)
            if d == 0:
                v = 0.48
            elif d == 1:
                v = 0.34 if lit else 1.80
            elif d == 2:
                v = 0.55 if lit else 1.45
            elif d == 3:
                v = 0.80 if lit else 1.12
            else:
                dx = (x - 15.5) / 12.0
                dy = (y - 15.5) / 12.0
                v = (1.0 - 0.13 * min(1.0, dx * dx + dy * dy)) * floor[y][x]
                # The shadow the upper-left lip casts on the floor, three
                # texels falling off: light comes from the upper left on
                # every picture in the game, so a hole is darkest just
                # under its lit-from-behind rim. Without it the floor was
                # one flat value right up to the chamfer and a slot read
                # as a square drawn on the stone rather than cut into it.
                near = min(t, l)
                if near <= 6:
                    v *= (0.72, 0.83, 0.93)[near - 4]
            m[y][x] = v
    return m, a


def clay_board(face, seed, pressed=False, bottom_line=False, open_bottom=False,
               open_right=False, right_line=False):
    """A fired clay tile: an incised line inside its rim, a stamped dot
    in each corner.

    The corners are cut off (alpha 0 on the corner texel): a tile with
    square corners is a rectangle out of code, and one texel taken off
    each is the cheapest thing that says "made by hand".
    """
    clay = grain(seed, 20, 0.034)
    m = blank()
    a = blank(1.0)
    for y in range(N):
        for x in range(N):
            t, l, b, r, d = depths(x, y)
            lit = lit_side(x, y) != pressed
            v = face * clay[y][x]
            corner = min(t, b) + min(l, r)
            if corner == 0 and not (open_bottom and b == 0) and not (open_right and r == 0):
                a[y][x] = 0.0
            if d == 0:
                v = 0.30 if not (open_bottom and d == b) else v
            elif d == 1:
                v = 1.90 if lit else 0.50
            elif d == 2:
                v = 1.30 * face if lit else 0.74 * face
            elif d == 4:
                # An incised line inside the rim, the same all the way
                # along. **Not a ring of dots**, which was the first cut:
                # a button's frame is *stretched* along its edge, not
                # tiled (`Painter::board`), and on a button eight times
                # wider than tall every dot came out a dash.
                v = 0.62 * face
            if 3 <= t <= 4 and 3 <= l <= 4 or 3 <= t <= 4 and 3 <= r <= 4 \
                    or 3 <= b <= 4 and 3 <= l <= 4 or 3 <= b <= 4 and 3 <= r <= 4:
                # ...and a stick pressed into each corner, where the
                # nine-slice keeps the picture whole: a stamped dot that
                # stays a dot at any width.
                v = 0.42
            if bottom_line and b <= 1:
                v = 0.30
            if open_right and r <= 3 and r < min(t, b):
                v = face * clay[y][x]
                a[y][x] = 1.0
            if right_line and r <= 1:
                v = 0.30
            m[y][x] = v
    return m, a


def clay_grip():
    m, a = clay_board(1.05, 5711)
    for y in range(N):
        for x in range(N):
            if 7 <= x <= N - 8 and 11 <= y <= 21 and (y - 11) % 5 in (0, 1):
                m[y][x] *= 0.50 if (y - 11) % 5 == 0 else 1.50
    return m, a


def stone_rule():
    """An incised line: a dark cut and the lit lip below it."""
    m = blank()
    a = blank(0.0)
    for y in range(N):
        v, alpha = 1.0, 0.0
        if y in (14, 15):
            v, alpha = 0.32, 0.88
        elif y == 16:
            v, alpha = 1.95, 0.60
        m[y] = [v] * N
        a[y] = [alpha] * N
    return m, a


def stone_pieces():
    """Variant three: dressed stone in relief, buttons of fired clay."""
    return {
        "panel.png": stone_panel(),
        "tray.png": stone_hollow(0.62, 1.45, 3701),
        "well.png": stone_hollow(0.34, 1.85, 3702),
        "slot.png": stone_slot(3801),
        "slot_hover.png": slot_hover(),
        "slot_selected.png": slot_selected(),
        "slot_blocked.png": slot_blocked(),
        "button.png": clay_board(1.0, 4701),
        "button_hover.png": clay_board(1.16, 4702),
        "button_down.png": clay_board(0.84, 4703, pressed=True),
        "tab_on.png": clay_board(1.10, 4801, open_bottom=True),
        "tab_off.png": clay_board(0.86, 4802, bottom_line=True),
        "track.png": stone_hollow(0.44, 1.55, 3703),
        "grip.png": clay_grip(),
        "rule.png": stone_rule(),
        "rail_on.png": clay_board(1.10, 4803, open_right=True),
        "rail_off.png": clay_board(0.86, 4804, right_line=True),
    }


VARIANTS = {"hide": hide_pieces, "wood": wood_pieces, "stone": stone_pieces}

# Which variant the game wears. `UI_SKIN_VARIANT` draws another one, for
# the comparison sheets; see `ui::style`'s module notes for why this one.
VARIANT = os.environ.get("UI_SKIN_VARIANT", "stone")


def blotch(m, border):
    """The test's own measure (widgets_tests.rs), so a variant that would
    fail it is caught here, while it is being drawn."""
    side = N - 2 * border
    at = lambda x, y: m[border + y][border + x]
    vals = [at(x, y) for y in range(side) for x in range(side)]
    mean = sum(vals) / len(vals)
    spread = math.sqrt(sum((v - mean) ** 2 for v in vals) / len(vals)) / mean
    worst = 0.0
    for y in range(side - 3):
        for x in range(side - 3):
            patch = sum(at(x + i, y + j) for j in range(4) for i in range(4)) / 16.0
            worst = max(worst, abs(patch - mean) / mean)
    return worst, spread


def main():
    os.makedirs(OUT, exist_ok=True)
    pieces = VARIANTS[VARIANT]()
    for name, border in (("panel.png", 8), ("tray.png", 6), ("well.png", 6), ("track.png", 6)):
        worst, spread = blotch(pieces[name][0], border)
        print(f"{name:20s} blotch {worst * 100:.2f}% spread {spread * 100:.2f}%")
        if worst >= 0.02 or spread <= 0.01:
            raise SystemExit(name + " would fail the blotch test")
    images = []
    for name, (m, a) in pieces.items():
        images.append((name, save(m, a, name)))
        mean = sum(m[y][x] for y in range(N) for x in range(N)) / (N * N)
        print(f"{name:20s} mean multiplier {mean:.3f}")

    # The sheet, at 8x on a grey ground, the way pixel-skill asks for it.
    scale, pad = 8, 10
    cols = 5
    rows = (len(images) + cols - 1) // cols
    size = N * scale
    sheet = Image.new("RGBA", (cols * (size + pad) + pad, rows * (size + pad + 12) + pad), (60, 60, 60, 255))
    for i, (name, im) in enumerate(images):
        cx = (i % cols) * (size + pad) + pad
        cy = (i // cols) * (size + pad + 12) + pad
        sheet.alpha_composite(im.resize((size, size), Image.NEAREST), (cx, cy))
    where = os.environ.get("UI_SKIN_SHEET")
    if where:
        sheet.save(where)
    print("wrote", len(images), "pictures")


if __name__ == "__main__":
    main()
