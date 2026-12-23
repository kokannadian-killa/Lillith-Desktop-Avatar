"""csall.py video out.png [x0,y0,x1,y1]: every 2nd frame chest crop, 14 cols"""
import cv2,sys
from PIL import Image,ImageDraw
v,out=sys.argv[1:3]; x0,y0,x1,y1=[int(t) for t in (sys.argv[3] if len(sys.argv)>3 else '540,120,760,320').split(',')]
cap=cv2.VideoCapture(v); t=[];i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i%2==0:
        im=Image.fromarray(cv2.cvtColor(cv2.resize(f[y0:y1,x0:x1],(132,120)),cv2.COLOR_BGR2RGB)); ImageDraw.Draw(im).text((2,2),str(i),fill=(255,0,0)); t.append(im)
    i+=1
cols=14; S=Image.new('RGB',(cols*132,((len(t)+cols-1)//cols)*120))
for k,x in enumerate(t): S.paste(x,((k%cols)*132,(k//cols)*120))
S.save(out)
