import sys; sys.path.insert(0,'/workspace/lillith/fluid3_work')
import numpy as np
from PIL import Image, ImageDraw
from interp import inbetween
exec(open('/workspace/lillith/fluid3_work/scan.py').read().split('root = sys.argv')[0])
c,a,b,out=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4]
j,fr=frames(c); seq=[]
for i in range(a,b): seq += [(str(i),fr[i]),(f'{i}.5',inbetween(fr[i],fr[(i+1)%len(fr)]))]
cw=260; im=Image.new('RGB',(cw*len(seq)//2+1, 800),(40,40,48)); dr=ImageDraw.Draw(im)
for k,(n,f) in enumerate(seq):
    bg=Image.new('RGBA',(400,400),(40,40,48,255)); bg.alpha_composite(Image.fromarray(f))
    im.paste(bg.convert('RGB').crop((70,0,330,400)),((k//2)*cw,(k%2)*400)); dr.text(((k//2)*cw+3,(k%2)*400+3),n,fill=(255,255,0))
im.save(out)
