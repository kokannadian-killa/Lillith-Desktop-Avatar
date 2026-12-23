import cv2,sys,numpy as np
from PIL import Image
v=sys.argv[1]; cap=cv2.VideoCapture(v); fr=[]; i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i%16==0: fr.append(cv2.cvtColor(f[60:180,570:710],cv2.COLOR_BGR2RGB))
    i+=1
Image.fromarray(np.hstack(fr)).save(sys.argv[2])
