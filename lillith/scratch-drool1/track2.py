"""track.py: per-output-frame lip + cleavage points in SOURCE px (chain frames idx 1,3,..,383 1-based)."""
import cv2,numpy as np,json,sys
V='/workspace/lillith/assets/source/video/thirsty_pant_drool_lean/thirsty_pant_drool_lean_chain.mp4'
cap=cv2.VideoCapture(V);fr=[];i=0
while True:
    ok,f=cap.read()
    if not ok:break
    if i%2==0 and len(fr)<192: fr.append(cv2.cvtColor(f,cv2.COLOR_BGR2GRAY))
    i+=1
# (name, point, patch box relative to point)
WR=float(sys.argv[1]); OUT=sys.argv[2]
P={'lip':((621,176),(-22,-26,22,10)),   # nose+mouth+chin, eyes excluded
   'clv':((613,252),(-26,-40,20,6))}     # sternum tattoo + cleavage top
out={}
for n,((px,py),(x0,y0,x1,y1)) in P.items():
    ref=fr[0][py+y0:py+y1,px+x0:px+x1].astype(np.float32); prev=ref.copy(); cur=np.array([px,py],float); pts=[]; sc=[]
    for k,g in enumerate(fr):
        R=28; cx,cy=int(round(cur[0])),int(round(cur[1]))
        win=g[cy+y0-R:cy+y1+R,cx+x0-R:cx+x1+R].astype(np.float32)
        r1=cv2.matchTemplate(win,ref,cv2.TM_CCOEFF_NORMED); r2=cv2.matchTemplate(win,prev,cv2.TM_CCOEFF_NORMED)
        r=WR*r1+(1-WR)*r2; _,mv,_,ml=cv2.minMaxLoc(r)
        # subpixel
        mx,my=ml
        def sp(a,b,c): d=a-2*b+c; return 0 if abs(d)<1e-6 else 0.5*(a-c)/d
        dx=sp(r[my,mx-1],r[my,mx],r[my,mx+1]) if 0<mx<r.shape[1]-1 else 0
        dy=sp(r[my-1,mx],r[my,mx],r[my+1,mx]) if 0<my<r.shape[0]-1 else 0
        cur=np.array([cx-R+mx+dx, cy-R+my+dy]); pts.append(cur.tolist()); sc.append(float(mv))
        nx,ny=int(round(cur[0])),int(round(cur[1])); prev=g[ny+y0:ny+y1,nx+x0:nx+x1].astype(np.float32)
    out[n]=pts; out[n+'_score']=sc
json.dump(out,open(OUT,"w"))
for n in P: s=np.array(out[n+'_score']); p=np.array(out[n]); print(n,'score min',s.min().round(2),'argmin',s.argmin(),'x',p[:,0].min().round(1),p[:,0].max().round(1),'y',p[:,1].min().round(1),p[:,1].max().round(1))
