import cv2,numpy as np,sys
c,step,x,y=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4])
V='/workspace/lillith/assets/source/video/'
import glob; p=(glob.glob(f'{V}{c}/{c}_chain.mp4')+glob.glob(f'{V}{c}/chain.mp4'))[0]
cap=cv2.VideoCapture(p); fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i%step==0:
        t=f[y-80:y+120, x-120:x+120].copy(); t=cv2.resize(t,(216,180))
        cv2.putText(t,str(i),(3,14),0,0.45,(0,0,255),1); fr.append(t)
    i+=1
per=48
for s in range(0,len(fr),per):
    ch=fr[s:s+per]; ch+= [np.full_like(fr[0],255)]*(per-len(ch))
    rows=[np.hstack(ch[r*8:(r+1)*8]) for r in range(6)]
    cv2.imwrite(f'cov/{c}_{s//per:02d}.png',np.vstack(rows))
print(c,i,'frames',len(fr),'tiles')
