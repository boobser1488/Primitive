"""The churn's pictures: its icon, a pat of butter, butter's cut face and a
bowl of buttermilk. Recoloured from the dairy's own pictures."""
import sys
sys.path.insert(0, r'C:/Users/Admin/Downloads/flatcraft/.claude/skills/pixel-textures')
from texlib import *
from PIL import Image

BUTTER = (226, 196, 104)


def recolour_icon(base, mid, cap=1.15):
    """`recolour`, over the opaque pixels only, keeping the alpha."""
    opaque = [(x, y) for y in range(16) for x in range(16) if base.getpixel((x, y))[3]]
    mean = sum(lum(base.getpixel(p)) for p in opaque) / len(opaque)
    out = Image.new('RGBA', (16, 16), (0, 0, 0, 0))
    for (x, y) in opaque:
        p = base.getpixel((x, y))
        r = min(cap, lum(p) / mean)
        out.putpixel((x, y), tuple(clamp(mid[i] * r) for i in range(3)) + (p[3],))
    return out

# A pat of butter: the curd's lump in butter's yellow, a touch less contrast.
pat = recolour_icon(load('food/curd.png'), BUTTER, cap=1.12)
save(pat, 'food/butter.png')

# Butter's cut face, for the lumps floating in the churn: the milk's surface
# in butter's yellow.
cut = to_image(recolour(load('food/barrel_milk.png'), BUTTER, cap=1.12)[0])
save(cut, 'food/butter_cut.png')

# A bowl of buttermilk: the bowl of milk with its milk recoloured thin and
# sour -- a greyer, greener white.
bowl = load('food/bowl_milk.png')
out = bowl.copy()
for y in range(16):
    for x in range(16):
        p = bowl.getpixel((x, y))
        if p[3] and lum(p) > 150 and p[0] > 150 and abs(p[0] - p[2]) < 40:
            l = lum(p) / 200.0
            out.putpixel((x, y), (clamp(200 * l), clamp(198 * l), clamp(150 * l), p[3]))
save(out, 'food/bowl_buttermilk.png')

# The churn's icon: the barrel's staves narrowed into a tall tub, and the
# dasher's handle standing out of its lid.
barrel = load('terrain/barrel_item.png')
icon = Image.new('RGBA', (16, 16), (0, 0, 0, 0))
# The barrel's body squeezed to ten wide and twelve high, standing on the
# bottom row.
body = barrel.crop((2, 0, 14, 16)).resize((10, 12), Image.NEAREST)
icon.alpha_composite(body, (3, 4))
# The dasher: a pale stick from the lid to the top row, a texel and a half
# wide (two columns, the right one shaded), leaning a column to the right
# at the top as the items do.
wood_lit, wood_dark = (176, 140, 92), (128, 98, 62)
for y in range(0, 5):
    x = 8 if y >= 2 else 9
    icon.putpixel((x, y), wood_lit + (255,))
    icon.putpixel((x + 1, y), wood_dark + (255,))
# The lid's ring round the handle: a darker band on the top row of the tub.
for x in range(4, 12):
    p = icon.getpixel((x, 4))
    if p[3]:
        icon.putpixel((x, 4), (clamp(p[0] * 0.75), clamp(p[1] * 0.75), clamp(p[2] * 0.75), 255))
save(icon, 'furniture/churn_item.png')

# A before-and-after sheet, into the scratch folder the script is run beside.
sheet(['food/butter.png', 'food/butter_cut.png', 'food/bowl_buttermilk.png', 'furniture/churn_item.png',
       'food/bowl_milk.png', 'terrain/barrel_item.png'], 'after_churn.png')
