"""single-frame matte dropouts: pixels both flow-compensated neighbours agree are solid but frame i lost. --apply fills them."""
import sys, json, numpy as np; from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/fluid3_work'); from interp import flow,warp,_pm
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; apply='--apply' in sys.argv; clips=[a for a in sys.argv[2:] if not a.startswith('--')]
rep={}
for c in clips:
    sp=f'{G}/{c}/{c}_sheet.png'; S=np.asarray(Image.open(sp).convert('RGBA')).copy(); n=S.shape[1]//400
    orig=S.copy(); fr=lambda i:orig[:,(i%n)*400:(i%n)*400+400]; comps={}; tot=0
    for i in range(n):
        p0,p1,pi=_pm(fr(i-1)),_pm(fr(i+1)),_pm(fr(i))
        # warp both neighbours onto frame i (flow from i to neighbour, backward sample)
        w0=warp(p0,flow(pi,p0),1.0); w1=warp(p1,flow(pi,p1),1.0)
        a0,a1,ai=w0[...,3],w1[...,3],pi[...,3]
        agree=np.abs(a0-a1)<40; drop=agree&(np.minimum(a0,a1)-ai>80)
        lab,k=nd.label(drop,np.ones((3,3),bool)); keep=np.zeros_like(drop)
        for L in range(1,k+1):
            m=lab==L; s=int(m.sum())
            if s>=8: keep|=m
        if not keep.any(): continue
        lab,k=nd.label(keep,np.ones((3,3),bool)); info=[]
        for sl,L in zip(nd.find_objects(lab),range(1,k+1)): info.append((int((lab==L).sum()),sl[0].start,sl[0].stop,sl[1].start,sl[1].stop))
        comps[i]=info; tot+=int(keep.sum())
        if apply:
            reg=nd.binary_dilation(keep,iterations=2); mid=(w0+w1)/2
            wgt=nd.gaussian_filter(reg.astype(np.float32),0.8)*reg
            wgt=np.maximum(wgt,keep.astype(np.float32))[...,None]
            p=pi*(1-wgt)+mid*wgt; a=np.clip(p[...,3],0,255)
            a=np.maximum(a,ai)  # only ever adds coverage back
            rgb=np.where(a[...,None]>0.5,p[...,:3]/np.maximum(a[...,None],1e-3)*255,0)
            o=np.dstack([np.clip(rgb,0,255),a]).round().astype(np.uint8)
            cur=S[:,i*400:(i+1)*400]; ch=reg&(o[...,3]>cur[...,3]); cur[ch]=o[ch]
    rep[c]=dict(frames=len(comps),px=tot,comps={k:v for k,v in comps.items()})
    print(c,'dropout frames',len(comps),'px',tot,{k:[x[0] for x in v] for k,v in comps.items()},flush=True)
    if apply: Image.fromarray(S).save(sp,compress_level=9)
json.dump(rep,open('/workspace/lillith/thpolish_work/drop_'+('apply' if apply else 'scan')+'.json','w'))
