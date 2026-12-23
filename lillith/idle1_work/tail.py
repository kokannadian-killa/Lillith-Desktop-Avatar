"""Restore the self_hug tail in frames where despeck removed it: rigid-rotate the nearest neighbour's tail about its root
(angle interpolated between the two neighbours), align neighbour->target with ECC (affine, handles zoom), composite UNDER the target (add-only)."""
import sys, json, numpy as np, cv2; from PIL import Image
from scipy import ndimage as nd
G=sys.argv[1]; apply='--apply' in sys.argv
c='idle_tease_self_hug_tail_swish'; JOBS=[(27,26,28),(133,132,136),(134,132,136),(135,132,136)]
SHIFT143=(-22,-10)  # f143: shaft already reaches the left edge; restore only the arrowhead/stem of f142 shifted toward the edge (off-canvas part clipped)
sp=f'{G}/{c}/{c}_sheet.png'; S=np.asarray(Image.open(sp).convert('RGBA')).copy(); orig=S.copy()
fr=lambda i:orig[:,i*400:(i+1)*400].astype(np.float32)
def align(src,dst):
    a=cv2.GaussianBlur(dst[...,3]/255,(0,0),2).astype(np.float32); b=cv2.GaussianBlur(src[...,3]/255,(0,0),2).astype(np.float32)
    W=np.eye(2,3,dtype=np.float32)
    _,W=cv2.findTransformECC(a,b,W,cv2.MOTION_AFFINE,(cv2.TERM_CRITERIA_EPS|cv2.TERM_CRITERIA_COUNT,200,1e-6),None,5)
    return W
def warp(img,W): return cv2.warpAffine(img,W,(400,400),flags=cv2.INTER_LINEAR|cv2.WARP_INVERSE_MAP,borderValue=0)
def tail_of(n,T):
    A=fr(n); W=align(A,T); Aw=warp(A,W)
    body=nd.binary_dilation(T[...,3]>40,iterations=3)
    cand=(Aw[...,3]>30)&~body
    lab,k=nd.label(cand,np.ones((3,3),bool)); best=None
    for L in range(1,k+1):
        m=lab==L; s=m.sum()
        if s<40: continue
        lum=(Aw[...,:3][m].mean(1)).mean()
        if lum<110 and (best is None or s>best[1]): best=(m,s)
    if best is None: return None
    m=nd.binary_dilation(best[0],iterations=2)&(Aw[...,3]>0)&~(T[...,3]>200)
    # root: tail px touching the body
    near=m&nd.binary_dilation(T[...,3]>40,iterations=5); ys,xs=np.nonzero(near if near.any() else m)
    root=np.array([xs.mean(),ys.mean()])
    ty,tx=np.nonzero(m); d=np.hypot(tx-root[0],ty-root[1]); tip=np.array([tx[d.argmax()],ty[d.argmax()]])
    t=np.zeros_like(Aw); t[m]=Aw[m]
    return dict(t=t,root=root,ang=float(np.arctan2(*(tip-root)[::-1])),len=float(d.max()),px=int(m.sum()))
log={}
for i,a,b in JOBS:
    T=fr(i); ta,tb=tail_of(a,T),tail_of(b,T); s=(i-a)/(b-a)
    if ta is None or tb is None: log[i]='no tail in neighbour'; print(i,log[i]); continue
    dA=(tb['ang']-ta['ang']+np.pi)%(2*np.pi)-np.pi
    src,rot,root=(ta,s*dA,ta['root']*(1-s)+tb['root']*s) if s<=0.5 else (tb,-(1-s)*dA,ta['root']*(1-s)+tb['root']*s)
    M=cv2.getRotationMatrix2D(tuple(map(float,src['root'])),-np.degrees(rot),1.0); M[:,2]+=root-src['root']
    tw=cv2.warpAffine(src['t'],M,(400,400),flags=cv2.INTER_LINEAR,borderValue=0)
    # under-composite (target stays in front; only adds coverage)
    Ta=T[...,3:]/255; ka=tw[...,3:]/255
    oa=Ta+ka*(1-Ta); orgb=(T[...,:3]*Ta+tw[...,:3]*ka*(1-Ta))/np.maximum(oa,1e-4)
    o=np.dstack([orgb,oa[...,0]*255]); o=np.clip(o,0,255).round().astype(np.uint8)
    add=o[...,3].astype(int)-T[...,3]; ch=add>0
    cur=S[:,i*400:(i+1)*400]; cur[ch]=o[ch]
    log[i]=dict(src=a if s<=0.5 else b,rot_deg=round(float(np.degrees(rot)),1),px_added=int((add>8).sum()),angA=round(np.degrees(ta['ang']),1),angB=round(np.degrees(tb['ang']),1))
    print(i,log[i],flush=True)
T=fr(143); A=fr(142); P=np.zeros_like(A); reg=np.zeros((400,400),bool); reg[:362,:45]=True
P[reg]=A[reg]; M=np.float32([[1,0,SHIFT143[0]],[0,1,SHIFT143[1]]]); tw=cv2.warpAffine(P,M,(400,400),flags=cv2.INTER_LINEAR,borderValue=0)
Ta=T[...,3:]/255; ka=tw[...,3:]/255; oa=Ta+ka*(1-Ta); orgb=(T[...,:3]*Ta+tw[...,:3]*ka*(1-Ta))/np.maximum(oa,1e-4)
o=np.clip(np.dstack([orgb,oa[...,0]*255]),0,255).round().astype(np.uint8); add=o[...,3].astype(int)-T[...,3]; ch=add>0
cur=S[:,143*400:144*400]; cur[ch]=o[ch]; log[143]=dict(src=142,shift=SHIFT143,px_added=int((add>8).sum())); print(143,log[143])
json.dump(log,open('/workspace/lillith/idle1_work/tail_'+('apply' if apply else 'scan')+'.json','w'),indent=1)
Image.fromarray(S).save(sp if apply else '/workspace/lillith/idle1_work/tail_preview.png',compress_level=9)
