# chk.py take.mp4 out.png [step]: chest/torso crop (x500-780,y100-380) every step frames, 8 cols, labelled
import cv2,sys,numpy as np; from PIL import Image,ImageDraw
st=int(sys.argv[3]) if len(sys.argv)>3 else 3
cap=cv2.VideoCapture(sys.argv[1]); fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i%st==0:
        t=Image.fromarray(cv2.cvtColor(cv2.resize(f[90:390,490:790],(240,240)),cv2.COLOR_BGR2RGB)); ImageDraw.Draw(t).text((3,3),str(i),fill='red'); fr.append(np.array(t))
    i+=1
C=8; rows=[np.hstack(fr[k:k+C]+[np.zeros_like(fr[0])]*(C-len(fr[k:k+C]))) for k in range(0,len(fr),C)]
Image.fromarray(np.vstack(rows)).save(sys.argv[2])
