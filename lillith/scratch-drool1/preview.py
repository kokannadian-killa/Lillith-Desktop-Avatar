import sys,cv2,numpy as np; sys.path.insert(0,'/workspace/lillith/scratch-drool1')
import strand; from PIL import Image
ks=[int(x) for x in sys.argv[1].split(',')]; out=sys.argv[2]; s=float(sys.argv[3]) if len(sys.argv)>3 else 1.242
P=strand.simulate(); lip,clv=strand.endpoints()
V='/workspace/lillith/assets/source/video/thirsty_pant_drool_lean/thirsty_pant_drool_lean_chain.mp4'
cap=cv2.VideoCapture(V);i=0;tl=[]
while True:
    ok,f=cap.read()
    if not ok:break
    k=i//2
    if i%2==0 and k in ks:
        big=cv2.resize(cv2.cvtColor(f,cv2.COLOR_BGR2RGB),None,fx=s,fy=s,interpolation=cv2.INTER_AREA)
        m=(lip[k]+clv[k])/2*s; x0,y0=int(m[0]-110),int(m[1]-110)
        crop=np.dstack([big[y0:y0+220,x0:x0+220],np.full((220,220),255,np.uint8)])
        r=strand.render(crop,P[k],s,np.array([-x0,-y0],float))
        t=cv2.resize(r[...,:3],(330,330),interpolation=cv2.INTER_NEAREST).copy(); cv2.putText(t,f'k{k}',(4,16),0,0.5,(255,0,0),1); tl.append(t)
    i+=1
n=len(tl);cols=3;rows=(n+cols-1)//cols; tl+=[np.full_like(tl[0],255)]*(rows*cols-n)
Image.fromarray(np.vstack([np.hstack(tl[r*cols:(r+1)*cols]) for r in range(rows)])).save(out)
