"""The two worn pictures the shoulders and the hands brought: a cloak and a
pair of mittens, in the four greys of `worn/tunic.png` so `garment_tint`
colours them as it colours every other garment.

    python tools/textures/draw_worn_cloak_mittens.py

A cloak is drawn from behind, hanging from a clasp at the neck and wider at
the hem than the shoulders -- the one shape a tunic is not. Mittens are two
pouches with a thumb each, cuffed, which is what tells them from boots at
hotbar size.
"""
import os
from PIL import Image

OUT = os.path.join(os.path.dirname(__file__), '..', '..', 'assets', 'textures', 'worn')
KEY = {
    '.': (0, 0, 0, 0),
    'd': (214, 210, 204, 255),   # the lit edge
    'f': (246, 244, 240, 255),   # the cloth
    '8': (138, 134, 130, 255),   # a fold, a cuff
    '5': (84, 82, 80, 255),      # the shadow side
}

CLOAK = [
    '................',
    '................',
    '.......d5.......',
    '.....dd885d.....',
    '....dffffff5....',
    '...dffffffff5...',
    '...dff8fff8f5...',
    '..dfff8fff8ff5..',
    '..dfff8fff8ff5..',
    '..dff8ffff8fff5.',
    '.dfff8ffff8fff5.',
    '.dfff8fffff8ff5.',
    '.dff8ffffff8ff5.',
    '.d555555555555..',
    '................',
    '................',
]

MITTENS = [
    '................',
    '................',
    '................',
    '..ddd......ddd..',
    '.dfff5....dfff5.',
    '.dfff5....dfff5.',
    'dfffff5..dfffff5',
    'd5ffff5..d5ffff5',
    '.dffff5..dffff5.',
    '.dffff5..dffff5.',
    '.d8885...d8885..',
    '.d8885...d8885..',
    '.d5555...d5555..',
    '................',
    '................',
    '................',
]


def draw(rows, name):
    im = Image.new('RGBA', (16, 16))
    for y, row in enumerate(rows):
        assert len(row) == 16, (name, y)
        for x, c in enumerate(row):
            im.putpixel((x, y), KEY[c])
    im.save(os.path.join(OUT, name))


def main():
    draw(CLOAK, 'cloak.png')
    draw(MITTENS, 'mittens.png')


if __name__ == '__main__':
    main()
