"""MP4-aware light-edge fix: px fringeqa flags (white, plus light rim in frames with rim>=6) in frames I changed get RGB from nearest solid interior; alpha untouched."""
import sys, json, numpy as np; from PIL import Image; from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/scratch-fringeqa'); import fringeqa as F
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-winperch/assets/generated'; log={}
for c in sys.argv[1:]:
    sp=f'{G}/{c}/{c}_sheet.png'; S=np.asarray(Image.open(sp).convert('RGBA')).copy(); O=np.asarray(Image.open(f'/workspace/lillith/winperch_work/orig_{c}.png').convert('RGBA'))
    n=S.shape[1]//400; changed={i for i in range(n) if not np.array_equal(S[:,i*400:i*400+400],O[:,i*400:i*400+400])}; fixed={}
    for i,pk in F.frames_mp4(f'{G}/{c}/{c}.mp4',400,400):
        if i not in changed: continue
        col,araw,a,P=F.unpack(pk,400); wp,lp,sw,wm,lm,per=F.analyse(col,araw,a,P)
        m=wm.copy()
        if lp>=5: m|=lm
        if not m.any(): continue
        m=nd.binary_dilation(m,iterations=1)
        f=S[:,i*400:i*400+400]; sa=f[...,3]
        m&=sa>0
        ref=(sa>=247)&(nd.distance_transform_edt(sa>0)>=4)
        if not ref.any(): continue
        _,(ry,rx)=nd.distance_transform_edt(~ref,return_indices=True)
        f[m,:3]=f[ry[m],rx[m],:3]; fixed[i]=int(m.sum())
    if fixed: Image.fromarray(S).save(sp,compress_level=9)
    log[c]=fixed; print(c,'mp4-flagged edge px recoloured',fixed,flush=True)
json.dump(log,open('mfix_log.json','w'))
