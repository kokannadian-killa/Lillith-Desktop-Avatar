import cv2,sys,numpy as np
from PIL import Image
v,out,x0,y0,x1,y1,T=sys.argv[1],sys.argv[2],*map(int,sys.argv[3:8])
cap=cv2.VideoCapture(v);fr=[]
while True:
    ok,f=cap.read()
    if not ok:break
    fr.append(cv2.cvtColor(f[y0:y1,x0:x1],cv2.COLOR_BGR2RGB))
half=(len(fr)+1)//2
for k,part in enumerate([fr[:half],fr[half:]]):
    tiles=[cv2.resize(p,(T,T)) for p in part]
    for i,t in enumerate(tiles): cv2.putText(t,str(i+k*half),(3,14),0,0.45,(255,0,0),1)
    cols=10; rows=(len(tiles)+cols-1)//cols
    tiles+= [np.full((T,T,3),255,np.uint8)]*(rows*cols-len(tiles))
    Image.fromarray(np.vstack([np.hstack(tiles[r*cols:(r+1)*cols]) for r in range(rows)])).save(out.replace('.png',f'_{k}.png'))
