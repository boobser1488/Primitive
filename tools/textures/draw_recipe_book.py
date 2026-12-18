"""Pixel textures for the two leaves of Primitive's field journal."""
from pathlib import Path
from random import Random

from PIL import Image, ImageDraw


out = Path(__file__).resolve().parents[2] / "assets/textures/ui"
rng = Random(153)
page = Image.new("RGBA", (32, 32))
for y in range(32):
    for x in range(32):
        rim = min(x, y, 31 - y)
        shade = (29, 11, 4)[rim] if rim < 3 else 0
        shade += (0, 4, 13, 31, 62)[max(0, x - 27)]
        shade += rng.randrange(-3, 4) + (5 if rng.random() < 0.07 else 0)
        page.putpixel((x, y), (242 - shade, 221 - shade, 173 - shade, 255))
draw = ImageDraw.Draw(page)
for y in (0, 31):
    draw.line((0, y, 2, y), fill="#805027")
    draw.point((0, 1 if y == 0 else 30), fill="#805027")
page.save(out / "book_left.png")
page.transpose(Image.Transpose.FLIP_LEFT_RIGHT).save(out / "book_right.png")

icon = Image.new("RGBA", (32, 32))
draw = ImageDraw.Draw(icon)
draw.polygon([(1, 7), (13, 7), (16, 9), (19, 7), (30, 7),
              (30, 26), (19, 26), (16, 28), (13, 26), (1, 26)], fill="#402416")
for side in (0, 1):
    def x(i):
        return 31 - i if side else i
    draw.polygon([(x(3), 5), (x(11), 5), (x(15), 7), (x(15), 24),
                  (x(11), 22), (x(3), 22)], fill="#f5dca0")
    for y in (9, 12, 15, 18):
        draw.line((x(5), y, x(10 if y == 18 else 12), y), fill="#946538")
draw.polygon([(19, 5), (22, 5), (22, 15), (20, 13), (19, 15)], fill="#af3723")
icon.save(out / "book_open.png")
