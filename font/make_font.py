"""Makes src/font.bin and src/bold.bin from JetBrains Mono. Needs Pillow and fontTools.

Usage: python3 font/make_font.py JetBrainsMono-Medium.ttf src/font.bin
       python3 font/make_font.py JetBrainsMono-ExtraBold.ttf src/bold.bin

The file: how many characters, then their codes in order (4 bytes each), then
each character's picture: 24 by 52 dots, from 0 (clear) to 15 (solid). Dots are
stored as runs: a byte holds how solid they are times 16, plus how many, less 1.
"""
import struct
import sys

from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont

WIDTH, HEIGHT, BASELINE = 24, 52, 40
source = sys.argv[1]
known = TTFont(source).getBestCmap()
codes = [*range(0x20, 0x7F), *range(0xA0, 0x180), *range(0x391, 0x3CA), *range(0x400, 0x460)]
codes += [0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2026, 0x20AC, 0x2122]
codes += [0x2190, 0x2191, 0x2192, 0x2193, 0x21B5, 0x232B, 0x2500, 0x2502, 0x250C, 0x2510, 0x2514]
codes += [0x2518, 0x2588, 0x25A0, 0x25B2, 0x25BC, 0x25CF, 0x2605, 0x2713, 0x2717, 0xFFFD]
missing = [hex(c) for c in codes if c not in known]
if missing:
    print("not in the font:", *missing)
codes = sorted(c for c in codes if c in known)

font = ImageFont.truetype(source, 40, layout_engine=ImageFont.Layout.BASIC)
out = struct.pack("<I", len(codes)) + b"".join(struct.pack("<I", c) for c in codes)
for c in codes:
    image = Image.new("L", (WIDTH, HEIGHT))
    ImageDraw.Draw(image).text((0, BASELINE), chr(c), font=font, fill=255, anchor="ls")
    dots = [(v * 15 + 127) // 255 for v in image.tobytes()]
    at = 0
    while at < len(dots):
        run = 1
        while run < 16 and at + run < len(dots) and dots[at + run] == dots[at]:
            run += 1
        out += bytes([dots[at] << 4 | run - 1])
        at += run
open(sys.argv[2], "wb").write(out)
print(len(codes), "characters,", len(out), "bytes")
