"""chestsheet.py video out.png [step] [x0,y0,x1,y1]: chest crops of every step-th frame, 10 cols, tile 200x160, numbered."""
import cv2,sys,numpy as np
from PIL import Image,ImageDraw
v,out=sys.argv[1:3]; st=int(sys.argv[3]) if len(sys.argv)>3 else 3
box=[int(t) for t in sys.argv[4].split(',')] if len(sys.argv)>4 else None
cap=cv2.VideoCapture(v); i=0; tiles=[]
while True:
    ok,f=cap.read()
    if not ok: break
    if i%st==0:
        if box: x0,y0,x1,y1=box
        else:
            m=f.min(2)<235; ys,xs=np.nonzero(m); top,bot=ys.min(),ys.max(); h=bot-top
            y0=int(top+0.15*h); y1=int(top+0.45*h); cx=int(np.median(xs[(ys>y0)&(ys<y1)])); w=int((y1-y0)*1.25); x0,x1=cx-w//2,cx+w//2
        t=Image.fromarray(cv2.cvtColor(cv2.resize(f[max(0,y0):y1,max(0,x0):x1],(200,160)),cv2.COLOR_BGR2RGB)); ImageDraw.Draw(t).text((3,3),str(i),fill=(255,0,0)); tiles.append(t)
    i+=1
cols=10; rows=(len(tiles)+cols-1)//cols; S=Image.new('RGB',(cols*200,rows*160))
for k,t in enumerate(tiles): S.paste(t,((k%cols)*200,(k//cols)*160))
S.save(out); print(out,len(tiles),'tiles of',i)
