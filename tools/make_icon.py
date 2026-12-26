"""Draws the program's icon: assets/icon.png and assets/icon.ico. usage: make_icon.py"""
import os
from PIL import Image, ImageDraw

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'assets')
S = 1024
im = Image.new('RGBA', (S, S))
d = ImageDraw.Draw(im)
d.rounded_rectangle((32, 32, S - 32, S - 32), 200, fill=(16, 22, 14), outline=(78, 110, 23), width=20)
# Rising bars with a trend line: progress over time.
for i, h in enumerate((230, 350, 500)):
    x = 210 + i * 215
    d.rounded_rectangle((x, 800 - h, x + 150, 800), 28, fill=[(78, 110, 23), (125, 170, 38), (185, 242, 62)][i])
line = [(190, 480), (420, 370), (570, 420), (800, 190)]
d.line(line, fill=(239, 244, 232), width=36, joint='curve')
for x, y in (line[0], line[-1]):
    d.ellipse((x - 44, y - 44, x + 44, y + 44), fill=(239, 244, 232))
im = im.resize((256, 256), Image.LANCZOS)
im.save(os.path.join(out, 'icon.png'), optimize=True)
im.save(os.path.join(out, 'icon.ico'), sizes=[(n, n) for n in (16, 32, 48, 64, 128, 256)])
