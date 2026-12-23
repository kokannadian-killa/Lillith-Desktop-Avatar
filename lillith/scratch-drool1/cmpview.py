import cv2,numpy as np,json,sys
from PIL import Image
Ts=[json.load(open(p)) for p in ['track.json','track_ref.json','track_08.json']]; cols_=[(0,0,255),(0,200,0),(255,0,0)]
ks=[int(x) for x in sys.argv[1].split(',')]; out=sys.argv[2]
V='/workspace/lillith/assets/source/video/thirsty_pant_drool_lean/thirsty_pant_drool_lean_chain.mp4'
cap=cv2.VideoCapture(V);tl=[];i=0
while True:
    ok,f=cap.read()
    if not ok:break
    k=i//2
    if i%2==0 and k in ks:
        x0=int(Ts[1]['lip'][k][0])-60; y0=int(Ts[1]['lip'][k][1])-30
        c=cv2.resize(f[y0:y0+120,x0:x0+120],(360,360),interpolation=cv2.INTER_CUBIC)
        for g in range(0,120,10):
            col=(160,160,160) if (x0+g)%50 else (0,160,255)
            cv2.line(c,(g*3,0),(g*3,4),col,1); cv2.line(c,(0,g*3),(4,g*3),col,1)
        for T,cc in zip(Ts,cols_):
            for n in ('lip','clv'):
                x,y=T[n][k]; cv2.circle(c,(int((x-x0)*3),int((y-y0)*3)),3,cc,-1)
        cv2.putText(c,f'{k} x0={x0} y0={y0}',(8,20),0,0.5,(0,0,0),1)
        tl.append(cv2.cvtColor(c,cv2.COLOR_BGR2RGB))
    i+=1
n=len(tl);cols=3;rows=(n+cols-1)//cols; tl+=[np.full_like(tl[0],255)]*(rows*cols-n)
Image.fromarray(np.vstack([np.hstack(tl[r*cols:(r+1)*cols]) for r in range(rows)])).save(out)
