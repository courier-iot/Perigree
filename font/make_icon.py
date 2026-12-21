"""Makes src/icon.png, the icon of apps that don't bring their own. Needs Pillow.

Phones show only the middle two thirds, cut to a circle or another shape.
"""
import math

from PIL import Image, ImageDraw, ImageFilter

SIZE, FINE = 432, 4
big = SIZE * FINE
middle = big / 2


def ellipse(angle, wide, high):
    turn = math.radians(-24)
    x, y = math.cos(angle) * wide, math.sin(angle) * high
    return middle + x * math.cos(turn) - y * math.sin(turn), middle + x * math.sin(turn) + y * math.cos(turn)


icon = Image.new("RGB", (big, big), (10, 14, 28))
glow = Image.new("RGB", (big, big), (10, 14, 28))
ImageDraw.Draw(glow).ellipse([middle - 460, middle - 460, middle + 460, middle + 460], fill=(74, 48, 150))
icon = Image.blend(icon, glow.filter(ImageFilter.GaussianBlur(170)), 0.9)
draw = ImageDraw.Draw(icon)
for i in range(46):
    a, d = i * 2.399963, 230 + i * 14
    r = 3 + i * 7 % 6
    x, y = middle + math.cos(a) * d * 1.15, middle + math.sin(a) * d * 1.15
    draw.ellipse([x - r, y - r, x + r, y + r], fill=(170, 186, 235))


def orbit(first, last):
    points = [ellipse(math.radians(d), 500, 170) for d in range(first, last + 1)]
    draw.line(points, fill=(90, 209, 255), width=26, joint="curve")


orbit(180, 360)
draw.ellipse([middle - 270, middle - 270, middle + 270, middle + 270], fill=(110, 98, 220))
shade = Image.new("L", (big, big), 0)
ImageDraw.Draw(shade).ellipse([middle - 270, middle - 270, middle + 270, middle + 270], fill=150)
ImageDraw.Draw(shade).ellipse([middle - 370, middle - 370, middle + 210, middle + 210], fill=0)
icon.paste((38, 28, 96), mask=shade.filter(ImageFilter.GaussianBlur(30)))
draw = ImageDraw.Draw(icon)
orbit(0, 180)
x, y = ellipse(math.radians(62), 500, 170)
draw.ellipse([x - 54, y - 54, x + 54, y + 54], fill=(255, 255, 255))
icon.resize((SIZE, SIZE), Image.LANCZOS).quantize(128).save("src/icon.png", optimize=True)
