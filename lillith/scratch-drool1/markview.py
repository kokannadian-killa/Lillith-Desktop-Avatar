import cv2,numpy as np,json,sys
from PIL import Image
T=json.load(open(sys.argv[3] if len(sys.argv)>3 else 'track.json')); ks=[int(x) for x in sys.argv[1].split(',')]; out=sys.argv[2]
V='/workspace/lillith/assets/source/video/thirsty_pant_drool_lean/thirsty_pant_drool_lean_chain.mp4'
cap=cv2.VideoCapture(V);tl=[];i=0;Z=3
while True:
    ok,f=cap.read()
    if not ok:break
    k=i//2
    if i%2==0 and k in ks:
        cx=int(round((T['lip'][k][0]+T['clv'][k][0])/20))*10; cy=int(round((T['lip'][k][1]+T['clv'][k][1])/20))*10
        x0,y0=cx-50,cy-50
        c=cv2.resize(f[y0:y0+130,x0:x0+100],(100*Z,130*Z),interpolation=cv2.INTER_CUBIC)
        for g in range(0,131,10):
            cv2.line(c,(0,g*Z),(100*Z,g*Z),(0,190,0),1)
            if g<=100: cv2.line(c,(g*Z,0),(g*Z,130*Z),(0,190,0),1)
        for g in range(0,100,20): cv2.putText(c,str(x0+g),(g*Z+2,12),0,0.35,(255,0,0),1)
        for g in range(10,130,20): cv2.putText(c,str(y0+g),(2,g*Z-2),0,0.35,(255,0,0),1)
        for n,cc in (('lip',(0,0,255)),('clv',(255,0,255))):
            x,y=T[n][k]; cv2.circle(c,(int((x-x0)*Z),int((y-y0)*Z)),4,cc,1)
        cv2.putText(c,f'k{k}',(200,380),0,0.6,(0,0,255),2)
        tl.append(cv2.cvtColor(c,cv2.COLOR_BGR2RGB))
    i+=1
n=len(tl);cols=3;rows=(n+cols-1)//cols; tl+=[np.full_like(tl[0],255)]*(rows*cols-n)
Image.fromarray(np.vstack([np.hstack(tl[r*cols:(r+1)*cols]) for r in range(rows)])).save(out)
