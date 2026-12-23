"""closeups.py sheet out.png k1,k2,..  [--apply]: strand close-ups (canvas px) from a sheet; --apply composites first (preview)."""
import sys,json,numpy as np,cv2
from PIL import Image
sys.path.insert(0,'/workspace/lillith/scratch-drool1'); import strand
sh,out,ks=sys.argv[1],sys.argv[2],[int(x) for x in sys.argv[3].split(',')]; ap='--apply' in sys.argv
im=np.array(Image.open(sh).convert('RGBA')); XF=json.load(open('/workspace/lillith/scratch-drool1/xform_thirsty_pant_drool_lean.json'))
P=strand.simulate(); lip,clv=strand.endpoints(); tl=[]
for k in ks:
    cell=im[:,k*400:(k+1)*400].copy(); s=XF[k]['s']; o=np.array(XF[k]['o'])
    if ap: cell=strand.render(cell,P[k],s,o)
    a=cell[...,3:].astype(float)/255; g=(cell[...,:3]*a+np.array([128,128,128])*(1-a)).astype(np.uint8)
    m=((lip[k]+clv[k])/2*s+o).astype(int); h=int(max(60,np.linalg.norm(lip[k]-clv[k])*s*0.85))
    x0=max(0,min(400-2*h,m[0]-h)); y0=max(0,min(400-2*h,m[1]-h))
    t=cv2.resize(g[y0:y0+2*h,x0:x0+2*h],(300,300),interpolation=cv2.INTER_CUBIC).copy()
    cv2.putText(t,f'f{k} z{XF[k]["z"]:.2f}',(4,16),0,0.5,(255,0,0),1); tl.append(t)
cols=min(4,len(tl)); rows=(len(tl)+cols-1)//cols; tl+=[np.full_like(tl[0],255)]*(rows*cols-len(tl))
Image.fromarray(np.vstack([np.hstack(tl[r*cols:(r+1)*cols]) for r in range(rows)])).save(out); print(out)
