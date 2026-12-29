#!/usr/bin/env python3
"""Writes the outlines of a font as data for the text step: font.py <font.ttf> <file.json>. Needs fonttools and skia-pathops.

Each character has its advance and its outlines as flat lists: a start point, then `x y` for a line or `cx cy x y` for a
quadratic curve. Parts of a letter that cross each other are one outline, because the solid needs clean lines."""

import json
import string
import sys

import pathops
from fontTools.ttLib import TTFont

CHARACTERS = string.printable[:95] + "ÇĞİÖŞÜçğıöşüÂÎÛâîûÄÉÈÊËÀÁÅÃÆÑÓÒÔÕØÚÙÝäéèêëàáåãæñóòôõøúùýßœŒ°±×÷·•–—’“”€²³µΩ"

font = TTFont(sys.argv[1])
glyphs, names = font.getGlyphSet(), font.getBestCmap()
out = {}
for c in CHARACTERS:
    name = names.get(ord(c))
    if not name:
        continue
    path = pathops.Path()
    glyphs[name].draw(path.getPen(glyphSet=glyphs))
    path.simplify(fix_winding=True, keep_starting_points=False)
    outlines = []
    for verb, points in path:
        flat = [int(v) if v == int(v) else round(v, 3) for p in points for v in p]
        if verb == pathops.PathVerb.MOVE:
            outlines.append([flat])
        elif verb in (pathops.PathVerb.LINE, pathops.PathVerb.QUAD):
            outlines[-1].append(flat)
        elif verb != pathops.PathVerb.CLOSE:
            raise SystemExit(f"{c}: a curve of another kind")
    out[c] = [font["hmtx"][name][0], outlines]
head = {"font": "Barlow SemiBold", "licence": "OFL-1.1", "em": font["head"].unitsPerEm, "capital": font["OS/2"].sCapHeight, "glyphs": out}
with open(sys.argv[2], "w", encoding="utf-8") as f:
    json.dump(head, f, ensure_ascii=False, separators=(",", ":"))
    f.write("\n")
print(len(out), "characters, missing:", [c for c in CHARACTERS if c not in out])
