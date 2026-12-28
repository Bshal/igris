# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Turns the renders into the small pictures Igris embeds: python art/finish.py <folder with .rgba files> art
import sys; from PIL import Image, ImageChops
P, O = sys.argv[1:3]; BG = (10, 11, 12); s = lambda a, b, x: (lambda q: q * q * (3 - 2 * q))(min(1, max(0, (x - a) / (b - a))))
def load(n):
    b = open(f'{P}/{n}.rgba', 'rb').read(); i = b.index(b'\n') + 1; w, h = map(int, b[:i].split()); return Image.frombytes('RGBA', (w, h), b[i:])
def over(im): g = Image.new('RGBA', im.size, BG + (255,)); g.alpha_composite(im); return g.convert('RGB')
W = 2000
def scene(n):
    im = load(n); w, h = im.size; im = im.resize((W, h * W // w), Image.LANCZOS); w, h = im.size; im = im.crop((0, int(h * .20), W, int(h * .86))); w, h = im.size; m = Image.new('L', (w // 4, h // 4)); px = m.load()
    for y in range(h // 4):
        for x in range(w // 4): u = abs(x * 8 / w - 1); k = s(.050, .018, abs(x * 4 / w - .838)); px[x, y] = int(255 * max(s(.04, .80 - .22 * u, y * 4 / h), k * s(-.02, .16, y * 4 / h)) * (.62 + .30 * s(.15, .95, u)))  # calm in the middle, clearer in the corners
    im.putalpha(ImageChops.multiply(im.getchannel('A'), m.resize((w, h), Image.BICUBIC))); return im
a, g = scene('scene0'), scene('scene1'); over(a).save(O + '/ground.jpg', quality=84, optimize=True); over(g).save(O + '/grass.jpg', quality=82, optimize=True); g.getchannel('A').save(O + '/grass_a.jpg', quality=80, optimize=True)
over(load('logo0')).resize((800, 512), Image.LANCZOS).save(O + '/name.jpg', quality=92, subsampling=0, optimize=True); Image.merge('RGB', [c.point(lambda v, k=k, b=b: round(b + max(0, v - b) * k)) for c, k, b in zip(over(load('logo1')).split(), (.86, 1, .80), BG)]).resize((800, 512), Image.LANCZOS).save(O + '/eyes.jpg', quality=92, subsampling=0, optimize=True); print(a.size)
