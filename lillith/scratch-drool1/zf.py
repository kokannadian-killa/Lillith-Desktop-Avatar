import cv2,numpy as np,sys
from PIL import Image
v,out=sys.argv[1:3]; idx=[int(x) for x in sys.argv[3].split(',')]; x0,y0,x1,y1=[int(t) for t in sys.argv[4].split(',')]
cap=cv2.VideoCapture(v); fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i in idx: fr.append(cv2.cvtColor(f[y0:y1,x0:x1],cv2.COLOR_BGR2RGB))
    i+=1
rows=[np.hstack(fr[k:k+6]) for k in range(0,len(fr),6) if len(fr[k:k+6])==6]
Image.fromarray(np.vstack(rows)).save(out)
