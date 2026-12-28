# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Draws the two green eyes of the Igris name into res/igris.res, the icon inside the exe. Needs Pillow. Run it from this folder, and only when the icon changes."""
import io,struct; from PIL import Image,ImageDraw
EYE=[(20,11),(63,41),(10,38)]; R=10  # corners of the left eye, traced from art/eyes.jpg, and how round they are; 73 wide, 51 high
def draw(n):
    S=n*8; tile=Image.new('L',(S,S)); ImageDraw.Draw(tile).rounded_rectangle((0,0,S-1,S-1),S*0.25,fill=255)
    small=n<=24; gap=10 if small else 14; k=S*(0.86 if small else 0.74)/(146+gap); y=(S-51*k)/2; mask=Image.new('L',(S,S)); d=ImageDraw.Draw(mask)
    for side in(-1,1):
        q=[(S/2+side*(73+gap/2-px)*k,y+py*k) for px,py in EYE]; r=R*k; d.polygon(q,fill=255)
        for a,b in zip(q,q[1:]+q[:1]): d.line((a,b),fill=255,width=round(2*r))
        for a,b in q: d.ellipse((a-r,b-r,a+r,b+r),fill=255)
    top,low=(98,255,190),(52,222,150); green=Image.new('RGB',(1,S))
    for v in range(S): u=min(1,max(0,(v-y)/(51*k))); green.putpixel((0,v),tuple(round(a+(b-a)*u) for a,b in zip(top,low)))
    im=Image.new('RGB',(S,S),(13,16,17)); im.paste(green.resize((S,S)),(0,0),mask); im.putalpha(tile)
    return im.resize((n,n),Image.LANCZOS)
sizes=[16,20,24,32,48,64,256]; pn=[]
for n in sizes: b=io.BytesIO(); draw(n).save(b,'PNG',optimize=True); pn.append(b.getvalue())
def res(t,i,data): h=struct.pack('<IIHHHHIHHII',len(data),32,0xFFFF,t,0xFFFF,i,0,0x1010,0x409,0,0); return h+data+b'\0'*(-len(data)%4)
r=struct.pack('<IIHHHHIHHII',0,32,0xFFFF,0,0xFFFF,0,0,0,0,0,0); g=struct.pack('<HHH',0,1,len(sizes))
for i,(n,p) in enumerate(zip(sizes,pn),1): r+=res(3,i,p); g+=struct.pack('<BBBBHHIH',n%256,n%256,0,0,1,32,len(p),i)
open('igris.res','wb').write(r+res(14,1,g)); print(sum(map(len,pn)),'bytes of icon')
