import cv2,numpy as np,json,sys
from PIL import Image
T=json.load(open(sys.argv[1] if len(sys.argv)>1 else 'track.json')); step=int(sys.argv[2]) if len(sys.argv)>2 else 6; off=int(sys.argv[3]) if len(sys.argv)>3 else 0
V='/workspace/lillith/assets/source/video/thirsty_pant_drool_lean/thirsty_pant_drool_lean_chain.mp4'
cap=cv2.VideoCapture(V);tl=[];i=0
while True:
    ok,f=cap.read()
    if not ok:break
    k=i//2
    if i%2==0 and k<192 and (k-off)%step==0:
        f=f.copy()
        for n,c in (('lip',(0,0,255)),('clv',(0,200,0))):
            x,y=T[n][k]; cv2.circle(f,(int(round(x)),int(round(y))),2,c,-1)
        mx=int((T['lip'][k][0]+T['clv'][k][0])/2); my=int((T['lip'][k][1]+T['clv'][k][1])/2); t=cv2.cvtColor(cv2.resize(f[my-60:my+60,mx-60:mx+60],(200,200),interpolation=cv2.INTER_CUBIC),cv2.COLOR_BGR2RGB).copy(); cv2.putText(t,str(k),(2,14),0,0.45,(255,0,0),1); tl.append(t)
    i+=1
n=len(tl);cols=5;rows=(n+cols-1)//cols; tl+=[np.full_like(tl[0],255)]*(rows*cols-n)
Image.fromarray(np.vstack([np.hstack(tl[r*cols:(r+1)*cols]) for r in range(rows)])).save('/tmp/dr_track.png')
