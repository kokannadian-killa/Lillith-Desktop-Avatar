# zf2.py take.mp4 out.png f1,f2,... : full-res crop x540-740 y150-330 scaled 2x
import cv2,sys,numpy as np
from PIL import Image,ImageDraw
want=[int(x) for x in sys.argv[3].split(',')]; cap=cv2.VideoCapture(sys.argv[1]); i=0; out=[]
while True:
    ok,f=cap.read()
    if not ok: break
    if i in want:
        t=Image.fromarray(cv2.cvtColor(cv2.resize(f[150:330,540:740],(400,360)),cv2.COLOR_BGR2RGB)); ImageDraw.Draw(t).text((3,3),str(i),fill='red'); out.append(np.array(t))
    i+=1
Image.fromarray(np.hstack(out)).save(sys.argv[2])
