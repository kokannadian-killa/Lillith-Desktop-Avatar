# tk.py take.mp4 out.png : every 4th frame, crop around figure (x 380-900), 8 cols
import cv2,sys,numpy as np; from PIL import Image
cap=cv2.VideoCapture(sys.argv[1]); fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i%4==0: fr.append(cv2.cvtColor(cv2.resize(f[0:720,400:880],(240,360)),cv2.COLOR_BGR2RGB))
    i+=1
rows=[np.hstack(fr[k:k+10]+[np.zeros_like(fr[0])]*(10-len(fr[k:k+10]))) for k in range(0,len(fr),10)]
Image.fromarray(np.vstack(rows)).save(sys.argv[2])
