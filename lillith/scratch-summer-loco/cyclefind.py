#!/usr/bin/env python3
"""cyclefind.py <src_clip> <new_video> : find start s and period P (video frames) in the new xmas take so that
sampling N frames evenly over [s, s+P) best matches the source clip's leg silhouettes (pose phase / footfalls),
and the loop closes. Source frames come from the source video (info.json frame list) padded by K like the still.
Prints the best few and writes cf_<clip>.json with the 1-based frame list."""
import sys,json,subprocess,numpy as np,cv2
clip,vid=sys.argv[1],sys.argv[2]
info=json.load(open('info.json'))[clip]; pad=json.load(open(f'pad/{clip}_pad.json'))
K,ox,oy=pad['K'],pad['ox'],pad['oy']
def frames(v):
  p=subprocess.run(['ffmpeg','-v','error','-i',v,'-vf','scale=320:180','-f','rawvideo','-pix_fmt','rgb24','-'],capture_output=True).stdout
  return np.frombuffer(p,np.uint8).reshape(-1,180,320,3)
def legmask(f):
  m=(f.min(2)<225).astype(np.uint8); m=cv2.morphologyEx(m,cv2.MORPH_OPEN,np.ones((2,2),np.uint8))
  ys,xs=np.where(m)
  if len(ys)==0: return np.zeros((60,120),np.float32)
  t,b=ys.min(),ys.max(); y0=int(t+0.55*(b-t))
  sub=m[y0:b+1]; xs2=np.where(sub.any(0))[0]
  cx=int(np.median(np.where(m[int(t+0.3*(b-t)):y0])[1])) if (m[int(t+0.3*(b-t)):y0]).any() else int(xs.mean())
  out=np.zeros((60,120),np.float32); h=sub.shape[0]
  crop=sub[:, max(0,cx-60):cx+60]
  crop=cv2.resize(crop.astype(np.float32),(crop.shape[1],60))
  x0=60-min(60,cx); out[:, x0:x0+crop.shape[1]]=crop[:, :120-x0]
  return out
S=frames(info['video']); N=frames(vid)
first,step,fc=info['first'],info['step'],info['fc']
srcidx=[first-1+i*step for i in range(fc)]
def padf(f):
  sm=cv2.resize(f,(round(320*K),round(180*K))); cv=np.full((180,320,3),255,np.uint8)
  x,y=round(ox/4),round(oy/4); cv[y:y+sm.shape[0],x:x+sm.shape[1]]=sm[:180-y,:320-x]; return cv
SM=[legmask(padf(S[i])) for i in srcidx]
NM=[legmask(f) for f in N]
def iou(a,b): i=np.minimum(a,b).sum(); u=np.maximum(a,b).sum(); return i/max(u,1)
P0=fc*step; res=[]
for P in range(int(P0*0.75),int(P0*1.3)+1):
  for s in range(0,len(N)-P):
    idx=[s+round(i*P/fc) for i in range(fc)]
    sc=np.mean([iou(NM[j],SM[k]) for k,j in enumerate(idx)])
    loop=iou(NM[s],NM[s+P])
    res.append((sc*0.7+loop*0.3,sc,loop,s,P,idx))
res.sort(key=lambda r:-r[0])
for r in res[:5]: print(f'score={r[0]:.3f} phase={r[1]:.3f} loop={r[2]:.3f} s={r[3]+1} P={r[4]}')
b=res[0]; json.dump(dict(frames=[j+1 for j in b[5]],s=b[3]+1,P=b[4],phase=float(b[1]),loop=float(b[2])),open(f'cf_{clip}.json','w'))
# baseline: source self-consistency
SN=[legmask(padf(f)) for f in S]
for sh in range(0,P0,4): print('src self phase shift',sh, round(np.mean([iou(SN[(srcidx[k]+sh)%len(SN)],SM[k]) for k in range(fc)]),3))
