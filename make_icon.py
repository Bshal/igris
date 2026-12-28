# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Draws the Igris helmet into igris.ico and igris.res. Run only when the emblem changes."""
import io,struct; from PIL import Image,ImageDraw
def curve(p):  # M/L/C on a 24-unit grid -> points
    o=[]; t=p.split(); i=0
    while i<len(t):
        k=t[i]; n={'M':2,'L':2,'C':6}[k]; v=[float(a) for a in t[i+1:i+1+n]]; i+=n+1
        if k=='C':
            a=o[-1]; q=[a,(v[0],v[1]),(v[2],v[3]),(v[4],v[5])]
            for m in range(1,33): u=m/32; w=((1-u)**3,3*u*(1-u)**2,3*u*u*(1-u),u**3); o.append(tuple(sum(w[z]*q[z][c] for z in range(4)) for c in(0,1)))
        else: o.append((v[0],v[1]))
    return o
HELM='M 12 2.6 C 17.2 2.6 20 6.2 20 10.8 C 20 15.4 18.4 18.6 14.6 21.4 L 12 21.4 L 9.4 21.4 C 5.6 18.6 4 15.4 4 10.8 C 4 6.2 6.8 2.6 12 2.6'
def draw(n):
    S=n*8; im=Image.new('RGBA',(S,S)); d=ImageDraw.Draw(im); small=n<=24; bg=(19,21,22,255); d.rounded_rectangle((0,0,S-1,S-1),S*0.25,fill=bg)
    k=S/(30 if not small else 24.5); o=(S-24*k)/2; at=lambda p:[(o+x*k,o+y*k) for x,y in curve(p)]
    def stroke(p,w,c):
        q=at(p); w=w*k; d.line(q,fill=c,width=max(1,round(w)),joint='curve')
        for x,y in q: d.ellipse((x-w/2,y-w/2,x+w/2,y+w/2),fill=c)
    d.polygon(at(HELM),fill=(232,239,237,255)); stroke('M 12 14 L 12 24',2.0 if not small else 2.4,bg)  # the slit below the eyes
    for f in ('M 7.6 10.6 L 10.7 12.2','M 16.4 10.6 L 13.3 12.2'): stroke(f,4.0 if not small else 4.4,bg)
    for f in ('M 7.6 10.6 L 10.7 12.2','M 16.4 10.6 L 13.3 12.2'): stroke(f,1.9 if not small else 2.3,(61,220,151,255))
    return im.resize((n,n),Image.LANCZOS)
sizes=[16,20,24,32,48,64,256]; pn=[]
for n in sizes: b=io.BytesIO(); draw(n).save(b,'PNG',optimize=True); pn.append(b.getvalue())
off=6+16*len(sizes); o=struct.pack('<HHH',0,1,len(sizes))
for n,p in zip(sizes,pn): o+=struct.pack('<BBBBHHII',n%256,n%256,0,0,1,32,len(p),off); off+=len(p)
open('igris.ico','wb').write(o+b''.join(pn))
def res(t,i,data): h=struct.pack('<IIHHHHIHHII',len(data),32,0xFFFF,t,0xFFFF,i,0,0x1010,0x409,0,0); return h+data+b'\0'*(-len(data)%4)
r=struct.pack('<IIHHHHIHHII',0,32,0xFFFF,0,0xFFFF,0,0,0,0,0,0); g=struct.pack('<HHH',0,1,len(sizes))
for i,(n,p) in enumerate(zip(sizes,pn),1): r+=res(3,i,p); g+=struct.pack('<BBBBHHIH',n%256,n%256,0,0,1,32,len(p),i)
open('igris.res','wb').write(r+res(14,1,g)); draw(256).save('../Igris-icon.png'); print(sum(map(len,pn)),'bytes of icon')
