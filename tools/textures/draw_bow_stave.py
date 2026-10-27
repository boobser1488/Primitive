# The bow's own wood and its grip, as the bow's model wears them
# (assets/models/items/bow.bbmodel). Run from the repository root.
#
# Columns 0..7: the stave, grain running down the picture. Recoloured from
# furniture/post.png -- the wood every haft in the game wears -- keeping the
# post's light and shade per texel, so the grain is the game's grain: a pale
# sapwood back (columns 0..1), a warm heartwood belly (2..6), a dark edge (7).
# Columns 8..12: the grip -- a leather strap wound on the slant.
# Column 13: cord, rows 0..7 -- the whipping round the handle's ends and the
# string's loops at the nocks, turns of it lit and shadowed in pairs -- and
# sinew, rows 8..15, the composite bow's back.
# Columns 14..15: horn, rows 0..7 dark -- the self bow's nocks, a polished
# point at row 0 -- and rows 8..15 the composite bow's: amber horn for its
# belly and its string bridges (8..11), bone for its nocks (12..15).
# The models are built by tools/models/build_bow_models.py, which reads this
# layout; move a column here and move it there.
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


# The grip: a strap wound on the slant -- each turn a texel and a lap
# wide, lit on its upper edge, in shadow where the next turn laps over it.
# One straight slanted band a turn: a checker here read as basketwork.
LEATHER = [(0x3e, 0x26, 0x15), (0x64, 0x3e, 0x22), (0x80, 0x52, 0x2e), (0x98, 0x64, 0x3a)]
for y in range(16):
    for x in range(8, 13):
        turn = (y + (x - 8)) % 4
        tone = (LEATHER[0], LEATHER[3], LEATHER[2], LEATHER[1])[turn]
        im.putpixel((x, y), tone + (255,))

# Cord: turns in pairs, a lit one and a mid one, a shadow every third --
# straight across, since a whipping is wound square to the stave.
CORD = [(0x8a, 0x76, 0x4c), (0xb4, 0xa0, 0x70), (0xc4, 0xb2, 0x86)]
for y in range(8):
    im.putpixel((13, y), (CORD[2], CORD[1], CORD[0])[y % 3] + (255,))
# Sinew: pale, a little greyer and more even than the cord, laid along the
# stave, so its texels run in runs of two and three.
SINEW = [(0x9c, 0x8a, 0x66), (0xae, 0x9c, 0x76), (0xb8, 0xa6, 0x80)]
for y, k in zip(range(8, 16), (1, 1, 2, 2, 1, 0, 0, 1)):
    im.putpixel((13, y), SINEW[k] + (255,))

# Horn, dark: black-brown with an amber streak along it, the polished
# point lighter. Each column its own run so the two sides of a nock are
# not one flat colour.
HORN = [(0x24, 0x1a, 0x14), (0x34, 0x26, 0x1c), (0x4a, 0x36, 0x24), (0x6a, 0x50, 0x34), (0x8a, 0x70, 0x4c)]
dark = [(4, 3), (3, 2), (2, 1), (1, 2), (1, 1), (2, 0), (1, 1), (0, 0)]
for y, (a, b) in enumerate(dark):
    im.putpixel((14, y), HORN[a] + (255,))
    im.putpixel((15, y), HORN[b] + (255,))
# Pale horn, amber-grey with a darker streak, for the composite's belly.
PALE = [(0x6e, 0x5a, 0x40), (0x8c, 0x76, 0x54), (0xa4, 0x8e, 0x66), (0xb8, 0xa2, 0x78)]
for y, (a, b) in zip(range(8, 12), ((2, 1), (3, 1), (2, 0), (1, 2))):
    im.putpixel((14, y), PALE[a] + (255,))
    im.putpixel((15, y), PALE[b] + (255,))
# Bone: off-white, its end grain (row 15) a shade darker.
BONE = [(0xa8, 0xa0, 0x88), (0xc4, 0xbc, 0xa2), (0xd2, 0xca, 0xb0)]
for y, (a, b) in zip(range(12, 16), ((2, 1), (1, 2), (1, 1), (0, 0))):
    im.putpixel((14, y), BONE[a] + (255,))
    im.putpixel((15, y), BONE[b] + (255,))

out = T + 'arms/bow_stave.png'
im.save(out)
big = im.resize((128, 128), Image.NEAREST)
big.save(sys.argv[2] if len(sys.argv) > 2 else 'bow_stave_8x.png')
print(out)
