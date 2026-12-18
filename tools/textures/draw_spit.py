"""The spit's pictures: a roast's three stages over the raw flesh it
starts as, and the spit's icon.

Recoloured from the game's own flesh, never drawn from nothing. Run from
the repository root:

    python -I tools/textures/draw_spit.py
"""
import sys
sys.path.insert(0, '.claude/skills/pixel-textures')
sys.path.insert(0, r'C:/Users/Admin/Downloads/flatcraft/.claude/skills/pixel-textures')
from texlib import *
from PIL import Image

# ---- the roast, side by side: browned, done, charred ----
#
# The raw flesh's own grain, in the colours meat goes over a fire: a golden
# brown, a deep roast brown, and the black-brown of a side left down.
flesh = load('food/flesh.png')
for name, mid, cap in [('roast_browned', (176, 112, 62), 1.18),
                       ('roast_done', (122, 72, 38), 1.2),
                       ('roast_charred', (44, 34, 30), 1.3)]:
    save(to_image(recolour(flesh, mid, cap=cap)[0]), 'food/%s.png' % name)

# ---- the spit's icon: a peeled pole leaning right, a roast on it ----
stick_lit, stick_dark = (196, 168, 120), (140, 112, 74)
icon = Image.new('RGBA', (16, 16), (0, 0, 0, 0))
# The pole, from the lower left to the upper right, two texels thick.
for i in range(15):
    x, y = i, 14 - i
    icon.putpixel((x, y), stick_lit + (255,))
    if y + 1 < 16:
        icon.putpixel((x, y + 1), stick_dark + (255,))
# The roast on its middle: an oval laid on the pole's lean, lit from the
# upper left, darker at its lower rim, in the done colour.
roast = (150, 90, 46)
for y in range(16):
    for x in range(16):
        # Coordinates along and across the lean.
        u = ((x - 7.5) + (7.5 - y)) / 1.414
        v = ((x - 7.5) - (7.5 - y)) / 1.414
        if (u / 4.6) ** 2 + (v / 3.0) ** 2 <= 1.0:
            light = 1.0 + 0.18 * (-v / 3.0) - 0.08 * (u / 4.6)
            if (u / 4.6) ** 2 + ((v + 0.9) / 3.0) ** 2 > 1.0 and v > 0:
                light *= 0.72
            icon.putpixel((x, y), tuple(clamp(c * light) for c in roast) + (255,))
save(icon, 'furniture/spit_item.png')
