# The bow's own wood and its grip, as the bow's model wears them
# (assets/models/items/bow.bbmodel). Run from the repository root.
#
# Columns 0..7: the stave, grain running down the picture. Recoloured from
# furniture/post.png -- the wood every haft in the game wears -- keeping the
# post's light and shade per texel, so the grain is the game's grain: a pale
# sapwood back (columns 0..1), a warm heartwood belly (2..6), a dark edge (7).
# Columns 8..15: the grip -- a leather strap wound on the slant, a cord
# whipping round at both ends (rows 0..1 and 14..15).
import random
import sys
from PIL import Image

root = sys.argv[1] if len(sys.argv) > 1 else '.'
T = root + '/assets/textures/'
post = Image.open(T + 'furniture/post.png').convert('RGBA')
rng = random.Random(1415)

def lum(p):
    return 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]

mean = sum(lum(post.getpixel((x, y))) for x in range(16) for y in range(16)) / 256.0

def shade(col, k):
    return tuple(max(0, min(255, int(round(c * k)))) for c in col)

# Yew: cream sapwood on the back, orange-brown heartwood in the belly. Kept
# in the post's range of value so it sits beside the hafts, not above them.
SAP = (0xbb, 0xa0, 0x72)
HEART = (0x8a, 0x55, 0x2e)
EDGE = (0x5d, 0x3a, 0x22)
column = [SAP, SAP, HEART, HEART, HEART, HEART, HEART, EDGE]

im = Image.new('RGBA', (16, 16))
for y in range(16):
    for x in range(8):
        # The post's texel two columns over, so its strongest streaks fall
        # in the heartwood; its relative light, softened.
        k = lum(post.getpixel(((x + 6) % 16, y))) / mean
        k = 1.0 + (k - 1.0) * 0.8
        im.putpixel((x, y), shade(column[x], min(k, 1.15)) + (255,))
# The sapwood-heartwood line is not ruler-straight: it steps a texel in
# and out along the stave, in runs, never a lone dot.
y = 0
while y < 16:
    run = rng.randint(3, 5)
    side = rng.choice((1, 2))
    for yy in range(y, min(16, y + run)):
        src = (side + 6) % 16
        k = lum(post.getpixel((src, yy))) / mean
        k = 1.0 + (k - 1.0) * 0.8
        im.putpixel((side, yy), shade(SAP if side == 2 else HEART, min(k, 1.15)) + (255,))
    y += run
# A pin knot on the belly: two texels dark, one ring lighter above it.
for (x, y, col) in ((4, 9, (0x4a, 0x2c, 0x18)), (4, 10, (0x55, 0x33, 0x1c)), (4, 8, (0x9c, 0x66, 0x3a)), (5, 10, (0x6e, 0x42, 0x24))):
    im.putpixel((x, y), col + (255,))

# The grip: a strap wound on the slant -- each turn two texels wide, lit on
# its upper edge, in shadow where the next turn laps over it.
LEATHER = [(0x3e, 0x26, 0x15), (0x64, 0x3e, 0x22), (0x80, 0x52, 0x2e), (0x98, 0x64, 0x3a)]
CORD = [(0x92, 0x7e, 0x52), (0xbe, 0xaa, 0x78), (0xc8, 0xb6, 0x8a)]
for y in range(16):
    for x in range(8, 16):
        if y in (0, 1, 14, 15):
            # Whipping: turns of cord square round the stave, one a row.
            tone = CORD[2] if (y in (0, 14)) else CORD[1]
            if x in (8, 15):
                tone = CORD[0]
            im.putpixel((x, y), tone + (255,))
            continue
        # One straight slanted band a turn, three texels a period: the seam
        # where a turn laps the last in shadow, its lit upper edge, its body.
        # A checker here read as basketwork, not a strap.
        turn = (y + (x - 8)) % 4
        tone = (LEATHER[0], LEATHER[3], LEATHER[2], LEATHER[1])[turn]
        im.putpixel((x, y), tone + (255,))

out = T + 'arms/bow_stave.png'
im.save(out)
big = im.resize((128, 128), Image.NEAREST)
big.save(sys.argv[2] if len(sys.argv) > 2 else 'bow_stave_8x.png')
print(out)
