import sys,subprocess,numpy as np
from PIL import Image, ImageDraw
v,out=sys.argv[1],sys.argv[2]; step=int(sys.argv[3]); start=int(sys.argv[4]) if len(sys.argv)>4 else 0
TW=int(sys.argv[6]) if len(sys.argv)>6 else 200
p=subprocess.run(['ffmpeg','-v','error','-i',v,'-f','rawvideo','-pix_fmt','rgb24','-'],capture_output=True).stdout
F=np.frombuffer(p,np.uint8).reshape(-1,720,1280,3)
tiles=[]
for i in range(start,len(F),step):
  f=F[i]; m=f.min(2)<225; ys,xs=np.where(m); t,b=ys.min(),ys.max(); H=b-t
  sel=(ys>t+0.2*H)&(ys<t+0.5*H); cx=int(np.median(xs[sel]))
  y0=int(t+0.12*H); y1=int(t+0.55*H)
  im=Image.fromarray(np.ascontiguousarray(f[y0:y1, max(0,cx-160):cx+160])).resize((TW,int(TW*(y1-y0)/320)))
  d=ImageDraw.Draw(im); d.text((3,3),str(i+1),fill=(0,0,255)); tiles.append(im)
W=int(sys.argv[5]) if len(sys.argv)>5 else 10; th=max(t.height for t in tiles)
s=Image.new("RGB",(TW*W,th*((len(tiles)+W-1)//W)),'white')
for k,t in enumerate(tiles): s.paste(t,((k%W)*TW,(k//W)*th))
s.save(out); print(len(F),'frames',len(tiles),'tiles')
