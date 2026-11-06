"""The dyed garments' sheets: wool and cloth, each in the six dyes.

Run from the repository root:  python -I tools/textures/draw_dyed_garments.py

Each sheet is the undyed one (`players/garments/wool.png`, `cloth.png`,
drawn by `draw_garments.py`) with its own light and shade kept and the
colour taken from the dye -- the same numbers `dye::Dye::colour` gives the
pack's icons, so a blue tunic is one blue in the pack and on the body. Read
by `player_model::garment_layer`, in the order of `Dye::ALL`.

Recoloured rather than drawn again, because a dyed tunic *is* the tunic:
the weave, the seams and the hem are where they were, and only the colour
the vat put into the fibre is new. A dye darkens what it colours, so the
dyed sheet is never brighter than the undyed one was.
"""
from PIL import Image

T = 'assets/textures/players/garments/'

# `primitive_shared::dye::Dye::colour`, in `Dye::ALL`'s order.
DYES = [
    ('ochre', (0.70, 0.38, 0.24)),
    ('black', (0.24, 0.23, 0.24)),
    ('blue', (0.36, 0.47, 0.72)),
    ('yellow', (0.88, 0.76, 0.34)),
    ('brown', (0.45, 0.33, 0.22)),
    ('red', (0.74, 0.24, 0.21)),
]


def lum(p):
    return 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]


def dyed(base, colour):
    out = base.copy()
    px, po = base.load(), out.load()
    w, h = base.size
    solid = [lum(px[x, y]) for y in range(h) for x in range(w) if px[x, y][3] > 0]
    mean = sum(solid) / max(1, len(solid))
    for y in range(h):
        for x in range(w):
            r, g, b, a = px[x, y]
            if a == 0:
                continue
            rel = min(1.25, lum((r, g, b)) / mean)
            # The fibre's own brightness carries the weave; the dye is the
            # colour, at the undyed cloth's middle brightness.
            po[x, y] = tuple(int(max(0, min(255, round(c * 230 * rel)))) for c in colour) + (a,)
    return out


for material in ('wool', 'cloth'):
    base = Image.open(T + material + '.png').convert('RGBA')
    for name, colour in DYES:
        dyed(base, colour).save(T + f'{material}_{name}.png')
