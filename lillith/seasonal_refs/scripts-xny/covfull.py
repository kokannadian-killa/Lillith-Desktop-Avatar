import cv2,numpy as np,sys,glob
c,step=sys.argv[1],int(sys.argv[2]); x=int(sys.argv[3]) if len(sys.argv)>3 else 640
V='/workspace/lillith/assets/source/video/'
p=(glob.glob(f'{V}{c}/{c}_chain.mp4')+glob.glob(f'{V}{c}/chain.mp4'))[0]
cap=cv2.VideoCapture(p); fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok: break
    if i%step==0:
        t=cv2.resize(f[:, x-230:x+230],(150,236)); cv2.putText(t,str(i),(2,12),0,0.4,(0,0,255),1); fr.append(t)
    i+=1
per=48
for s in range(0,len(fr),per):
    ch=fr[s:s+per]; ch+=[np.full_like(fr[0],255)]*(per-len(ch))
    cv2.imwrite(f'cov/f_{c}_{s//per}.png',np.vstack([np.hstack(ch[r*12:(r+1)*12]) for r in range(4)]))
