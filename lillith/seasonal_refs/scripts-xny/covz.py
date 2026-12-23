import cv2,numpy as np,sys,glob
c,a,b,x,y=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4]),int(sys.argv[5])
V='/workspace/lillith/assets/source/video/'
p=(glob.glob(f'{V}{c}/{c}_chain.mp4')+glob.glob(f'{V}{c}/chain.mp4'))[0]
cap=cv2.VideoCapture(p); fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok or i>b: break
    if i>=a:
        t=f[y-70:y+80, x-100:x+100].copy(); t=cv2.resize(t,(320,240),interpolation=cv2.INTER_CUBIC)
        cv2.putText(t,str(i),(3,16),0,0.55,(0,0,255),2); fr.append(t)
    i+=1
per=12
for s in range(0,len(fr),per):
    ch=fr[s:s+per]; ch+=[np.full_like(fr[0],255)]*(per-len(ch))
    cv2.imwrite(f'cov/z_{c}_{a+s:03d}.png',np.vstack([np.hstack(ch[r*4:(r+1)*4]) for r in range(3)]))
