# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Writes the flat letter shapes that studio.rs sculpts: python art/letters.py out.mask
import sys; from PIL import Image, ImageDraw, ImageFont, ImageFilter
f = ImageFont.truetype('C:/Windows/Fonts/bahnschrift.ttf', 900); f.set_variation_by_axes([590, 84]); s = '\u0131gr\u0131s'; gap = 34
xs, x = [], 0
for c in s: xs.append(x); x += f.getlength(c) + (gap if c != 'r' else -14)
base = 900; im = Image.new('L', (int(x) + 160, 1300)); d = ImageDraw.Draw(im)
for c, p in zip(s, xs): d.text((80 + p, base), c, font=f, fill=255, anchor='ls')
im = im.filter(ImageFilter.GaussianBlur(11)).point(lambda v: 255 if v > 127 else 0).filter(ImageFilter.GaussianBlur(2))  # soften the corners
b = f.getbbox('\u0131', anchor='ls'); X = -b[1]; w = (b[0] + b[2]) / 2
open(sys.argv[1], 'wb').write(f'{im.width} {im.height} {X} {80} {base} {80 + xs[0] + w} {80 + xs[3] + w}\n'.encode() + im.tobytes()); print(im.size, X)
