#!/usr/bin/env python
"""Item icons for the player wiki, taken from the game's own textures.

    python -I tools/wiki/item_icons.py            # every name in item_icons.txt
    python -I tools/wiki/item_icons.py pebble campfire:item   # just these

Each name is a key of `assets/textures/blocks.toml`; the picture is found
the way the pack finds it (an `item` key first, since that is the inventory
icon where it differs from the face, then `side`, `all`, `top`) and written
as `wiki/img/items/<name>.png`, scaled up by a whole number with
nearest-neighbour so the pixels stay pixels.

**Why nearest-neighbour and a whole multiple, and why not just let the
browser scale the 16x16 file:** the wiki's `image-rendering: pixelated`
only helps in browsers that honour it; a blurred pebble on a phone is the
exact thing this is meant to prevent, and a file that is already 64x64
cannot be smoothed by anyone. Why not a sprite sheet: one file an icon is
what lets a page name an icon it needs and nothing else.

`name:face` picks a face on purpose (`log:top` for the cut end of a log).
A list entry that resolves to nothing is an error, not a skipped line: a
wiki card with a broken icon is worse than a run that stops.

Regenerate after a texture changes; the output is deterministic, so the
diff is exactly the textures that moved.
"""
import sys
import tomllib
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
TEXTURES = ROOT / "assets" / "textures"
OUT = ROOT / "wiki" / "img" / "items"
LIST = Path(__file__).with_name("item_icons.txt")
# 16 -> 48, the size the cards and the steps draw them at. It was 64 shown
# at 48: three quarters of a picture is no whole number, the browser's
# nearest neighbour dropped every fourth row and column, and a full face
# (the cobble) came out with ragged edges that read as a frame round it.
SCALE = 3


def centred(image: Image.Image) -> Image.Image:
    """The picture moved, by whole texels, so what is drawn sits in the
    middle of its square.

    **Why move it at all.** A texture is drawn where the game wants it on a
    face or in a hand, not where a card wants it: the stone axe head sits in
    the top right of its 16x16 (where the haft meets it), a stick leans
    left. In a card's well that read as a picture slipped into a corner --
    the owner's "the textures are not centred" -- after the well itself was
    centred round the file. A full face (cobblestone, a log) has nothing to
    move and is left as it is. Whole texels only, so the pixels stay on the
    grid the 3x scale keeps sharp; an odd gap leaves the extra texel on the
    right or the bottom. Rejected: trimming to the drawn part and scaling
    that up -- a pebble would come out as big as a log, and the sizes of
    things against each other are part of what a card says.
    """
    box = image.getchannel("A").getbbox()
    if box is None:
        return image
    left, top, right, bottom = box
    dx = (image.width - (right - left)) // 2 - left
    dy = (image.height - (bottom - top)) // 2 - top
    if dx == 0 and dy == 0:
        return image
    moved = Image.new("RGBA", image.size, (0, 0, 0, 0))
    moved.paste(image.crop(box), (left + dx, top + dy))
    return moved


def resolve(entry: str, table: dict) -> Path:
    name, _, face = entry.partition(":")
    if name not in table:
        raise SystemExit(f"{entry}: no such key in blocks.toml")
    value = table[name]
    if isinstance(value, str):
        rel = value
    else:
        order = [face] if face else ["item", "side", "all", "top"]
        rel = next((value[k] for k in order if k in value), None)
        if rel is None:
            raise SystemExit(f"{entry}: no {'/'.join(order)} picture in blocks.toml")
    path = TEXTURES / rel
    if not path.is_file():
        raise SystemExit(f"{entry}: {path} does not exist")
    return path


def entries(argv: list[str]) -> list[str]:
    if argv:
        return argv
    names = []
    for line in LIST.read_text(encoding="utf-8").splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            names.append(line)
    return names


def main(argv: list[str]) -> None:
    with open(TEXTURES / "blocks.toml", "rb") as f:
        table = tomllib.load(f)["textures"]
    OUT.mkdir(parents=True, exist_ok=True)
    for entry in entries(argv):
        src = resolve(entry, table)
        image = centred(Image.open(src).convert("RGBA"))
        scaled = image.resize((image.width * SCALE, image.height * SCALE), Image.NEAREST)
        # `log:top` is written as log_top so a face never overwrites the default.
        target = OUT / (entry.replace(":", "_") + ".png")
        scaled.save(target, optimize=True)
        print(f"{entry:24} {src.relative_to(TEXTURES)}  {image.width}x{image.height} -> {target.relative_to(ROOT)}")


if __name__ == "__main__":
    main(sys.argv[1:])
