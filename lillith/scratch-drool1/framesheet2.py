import cv2,sys,numpy as np
from PIL import Image
v,out,x0,y0,x1,y1,step=sys.argv[1],sys.argv[2],*map(int,sys.argv[3:8])
cap=cv2.VideoCapture(v);fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok:break
    if i%step==0: 
        t=cv2.cvtColor(cv2.resize(f[y0:y1,x0:x1],(200,200),interpolation=cv2.INTER_AREA),cv2.COLOR_BGR2RGB).copy(); cv2.putText(t,str(i),(3,16),0,0.5,(255,0,0),1); fr.append(t)
    i+=1
cols,rows=5,5;n=cols*rows
for k in range(0,len(fr),n):
    tiles=fr[k:k+n]; tiles+=[np.full((200,200,3),255,np.uint8)]*(n-len(tiles))
    Image.fromarray(np.vstack([np.hstack(tiles[r*cols:(r+1)*cols]) for r in range(rows)])).save(out.replace('.png',f'_{k//n}.png'))
