#!/usr/bin/env python3
"""Makes a picture of what stage.peri drew: stage.py drawn.txt picture.png
Steps of run.sh for it: stage=open:2400,1080 stage=ready:1920,1080,600000 stage=draw:/tmp/drawn.txt"""
import sys
from PIL import Image, ImageDraw, ImageFont
lines = [l.rstrip('\n').split('\t') for l in open(sys.argv[1])]
w, h = int(lines[0][1]), int(lines[0][2])
im = Image.new('RGB', (w, h), (70, 90, 120))
dx = dy = 0; stack = []; color = (255,) * 4; size = 20; align = 'LEFT'; width = 1; shade = False; path = []
def draw(f):
    global im
    top = Image.new('RGBA', (w, h)); f(ImageDraw.Draw(top)); im.paste(top, (0, 0), top)
def ink(): return (120, 80, 255, 255) if shade else color
for name, *v in lines[1:]:
    if name.startswith('words'):
        t = name[6:].replace('|', '\n')
        draw(lambda d: d.multiline_text((dx + w / 2, dy), t, font=ImageFont.truetype('DejaVuSans.ttf', size), anchor='ma', align='center', fill=color))
        continue
    n = []
    for x in v:
        try: n.append(float(x))
        except ValueError: n.append(x)
    if name == 'setColor': c = int(n[0]); color = (c >> 16 & 255, c >> 8 & 255, c & 255, c >> 24)
    elif name == 'setTextSize': size = n[0]
    elif name == 'setTextAlign': align = v[0]
    elif name == 'setStrokeWidth': width = n[0]
    elif name == 'setShader': shade = v[0] != '-'
    elif name == 'save': stack.append((dx, dy))
    elif name == 'restore': dx, dy = stack.pop()
    elif name == 'translate': dx += n[0]; dy += n[1]
    elif name == 'drawRoundRect': draw(lambda d: d.rounded_rectangle((n[0] + dx, n[1] + dy, max(n[0], n[2]) + dx, max(n[1], n[3]) + dy), n[4], fill=ink()))
    elif name == 'drawCircle': draw(lambda d: d.ellipse((n[0] + dx - n[2], n[1] + dy - n[2], n[0] + dx + n[2], n[1] + dy + n[2]), fill=ink()))
    elif name == 'drawLine': draw(lambda d: d.line((n[0] + dx, n[1] + dy, n[2] + dx, n[3] + dy), fill=ink(), width=round(width)))
    elif name == 'reset': path = []
    elif name in ('moveTo', 'lineTo'): path.append((n[0] + dx, n[1] + dy))
    elif name == 'drawPath': draw(lambda d: d.polygon(path, fill=ink()))
    elif name == 'drawText': draw(lambda d: d.text((n[1] + dx, n[2] + dy), v[0], font=ImageFont.truetype('DejaVuSans.ttf', size), anchor='ms' if align == 'CENTER' else 'ls', fill=color))
im.save(sys.argv[2])
