#!/usr/bin/env python3
"""Gives every animal a one-texel eye and a nose where its muzzle's face is.

**Why this exists.** A head's side used to wear its whole picture squeezed
onto however many sixteenths the side was, so the eye drawn in it -- two
texels by two, with a white glint over it -- came out a fifth of a texel
across on a hare. Every face is a piece of its picture one texel to a
sixteenth now (`animal_model::Part::cuts`), and the same two-by-two eye cut
at its true size is half the side of a hare's head: a hole, not an eye. A
voxel animal's eye is one dark texel, so that is what the head pictures carry:
the darkest pixel of the old eye, at its front, with the rest of it and the
glint painted over in the hide round it.

A muzzle's front is two to four texels across and is cut from the middle of
the nose picture; the nostrils were drawn out at its edges for a face sixteen
across, so a cut from the middle showed plain skin. The nose is two dark
texels at the middle now, on the row a cut two to four tall shows near its
top.

Idempotent: an eye that is already one texel and a nose already in the middle
are left as they are. Run from anywhere.
"""

import os

import numpy as np
from PIL import Image

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, os.pardir, "assets", "textures", "animals")
T = 16
HEAD, HEAD_M, NOSE = 1, 2, 5
# The birds' and the fishes' pictures keep their own: a beak has no
# nostrils, and a fish's mouth is its muzzle's end.
NO_NOSE = {"fowl", "gull", "duck", "fish", "cod", "trout", "pike", "herring", "crab", "frog"}


def lum(t):
    return 0.3 * t[..., 0] + 0.59 * t[..., 1] + 0.11 * t[..., 2]


def tile(sheet, slot):
    x, y = (slot % 4) * T, (slot // 4) * T
    return sheet[y:y + T, x:x + T]


def clusters(mask):
    seen, out = set(), []
    for y in range(T):
        for x in range(T):
            if mask[y, x] and (x, y) not in seen:
                stack, cl = [(x, y)], []
                seen.add((x, y))
                while stack:
                    cx, cy = stack.pop()
                    cl.append((cx, cy))
                    for dx in (-1, 0, 1):
                        for dy in (-1, 0, 1):
                            nx, ny = cx + dx, cy + dy
                            if 0 <= nx < T and 0 <= ny < T and mask[ny, nx] and (nx, ny) not in seen:
                                seen.add((nx, ny))
                                stack.append((nx, ny))
                out.append(cl)
    return out


def one_texel_eye(t, front_is_right):
    solid = t[..., 3] > 0
    if not solid.any():
        return
    l = lum(t.astype(float))
    mean = l[solid].mean()
    dark = (l < mean * 0.5) & solid
    eyes = [c for c in clusters(dark) if len(c) <= 9 and all(0 < x < T - 1 and 0 < y < T - 1 for x, y in c)]
    if not eyes:
        return
    eye = min(eyes, key=lambda c: sum(l[y, x] for x, y in c) / len(c) + 3 * abs(sum(y for _, y in c) / len(c) - 5))
    if len(eye) == 1:
        return
    xs = [x for x, _ in eye]
    ys = [y for _, y in eye]
    keep = (max(xs) if front_is_right else min(xs), min(ys))
    colour = t[keep[1], keep[0]].copy()
    darkest = min(eye, key=lambda p: l[p[1], p[0]])
    colour = t[darkest[1], darkest[0]].copy()
    # The glint: bright pixels touching the eye.
    glint = [(x, y) for y in range(max(0, min(ys) - 2), min(T, max(ys) + 2)) for x in range(max(0, min(xs) - 1), min(T, max(xs) + 2))
             if solid[y, x] and l[y, x] > mean * 1.35]
    ring = [t[y, x] for y in range(max(0, min(ys) - 2), min(T, max(ys) + 3)) for x in range(max(0, min(xs) - 2), min(T, max(xs) + 3))
            if solid[y, x] and (x, y) not in eye and (x, y) not in glint]
    if not ring:
        return
    hide = np.median(np.array(ring), axis=0).astype(np.uint8)
    for (x, y) in eye + glint:
        t[y, x] = hide
    t[keep[1], keep[0]] = colour


def middle_nose(t):
    solid = t[..., 3] > 0
    if not solid.any():
        return
    l = lum(t.astype(float))
    if l[7, 7] < l[solid].mean() * 0.6 and l[7, 8] < l[solid].mean() * 0.6:
        return
    mean = l[solid].mean()
    dark = (l < mean * 0.6) & solid
    if dark.any():
        ink = t[dark].astype(float).mean(axis=0).astype(np.uint8)
    else:
        ink = (t[solid].astype(float).mean(axis=0) * 0.35).astype(np.uint8)
        ink[3] = 255
    # The old nostrils out at the edges, painted over in the skin round them.
    skin = np.median(t[solid & ~dark], axis=0).astype(np.uint8) if (solid & ~dark).any() else t[8, 8]
    for y in range(T):
        for x in range(T):
            if dark[y, x]:
                t[y, x] = skin
    t[7, 7] = ink
    t[7, 8] = ink


def main():
    for name in sorted(os.listdir(ROOT)):
        if not name.endswith(".png"):
            continue
        path = os.path.join(ROOT, name)
        sheet = np.array(Image.open(path).convert("RGBA"))
        one_texel_eye(tile(sheet, HEAD), front_is_right=True)
        one_texel_eye(tile(sheet, HEAD_M), front_is_right=False)
        if name[:-4] not in NO_NOSE:
            middle_nose(tile(sheet, NOSE))
        Image.fromarray(sheet).save(path, optimize=True)
        print("eyes and nose:", name)


if __name__ == "__main__":
    main()
