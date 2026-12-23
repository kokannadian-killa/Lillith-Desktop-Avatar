"""Restore crop-edge tail/hair only in short gaps inside existing edge-piece runs.
Add-only from nearest neighbour. No canvas crop change. No invented geometry."""
import sys, json, numpy as np, cv2
from PIL import Image
from scipy import ndimage as nd
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1] if len(sys.argv)>1 else '/workspace/lillith/wt-polish-idle3/assets/generated'
apply='--apply' in sys.argv
CLIPS=['idle_tease_collar_tug_smirk','idle_tease_heels_click_wink']
S8=np.ones((3,3),bool)

def crop_edge_mask(cell):
    a=cell[...,3]
    lab,k=nd.label(a>16, S8)
    if not k: return np.zeros(a.shape, bool)
    sz=nd.sum(np.ones(a.shape),lab,range(1,k+1)).astype(int)
    main=int(np.argmax(sz))+1
    keep=np.zeros(a.shape, bool)
    for L in range(1,k+1):
        if L==main: continue
        s=int(sz[L-1])
        if s<3: continue
        ys,xs=np.nonzero(lab==L)
        if xs.min()<=0 or xs.max()>=399 or ys.min()<=0 or ys.max()>=391:
            keep|=(lab==L)
    return keep

def align(src, dst):
    a=cv2.GaussianBlur(dst[...,3]/255,(0,0),2).astype(np.float32)
    b=cv2.GaussianBlur(src[...,3]/255,(0,0),2).astype(np.float32)
    W=np.eye(2,3,dtype=np.float32)
    try:
        _,W=cv2.findTransformECC(a,b,W,cv2.MOTION_AFFINE,
            (cv2.TERM_CRITERIA_EPS|cv2.TERM_CRITERIA_COUNT,80,1e-5),None,3)
    except cv2.error:
        pass
    return W

def warp(img, W):
    return cv2.warpAffine(img,W,(400,400),flags=cv2.INTER_LINEAR|cv2.WARP_INVERSE_MAP,borderValue=0)

def gap_frames(has, max_gap=2):
    """Frames that are False but sit inside a True-run with gap length <= max_gap."""
    n=len(has); gaps=[]
    i=0
    while i<n:
        if has[i]: i+=1; continue
        j=i
        while j<n and not has[j]: j+=1
        # gap [i,j) bordered by has[i-1] and/or has[j]
        left=i>0 and has[i-1]; right=j<n and has[j]
        if left and right and (j-i)<=max_gap:
            gaps.extend(range(i,j))
        i=j
    return gaps

log={}
for c in CLIPS:
    sp=f'{G}/{c}/{c}_sheet.png'
    S=np.asarray(Image.open(sp).convert('RGBA'))
    n=S.shape[1]//400
    cells=[S[:,i*400:(i+1)*400].copy() for i in range(n)]
    has=[bool(crop_edge_mask(cells[i]).any()) for i in range(n)]
    targets=gap_frames(has, max_gap=2)
    restored=[]
    for i in targets:
        # nearest neighbour with piece
        nbr=None
        for d in range(1,4):
            for j in (i-d, i+d):
                if 0<=j<n and has[j]:
                    nbr=j; break
            if nbr is not None: break
        if nbr is None: continue
        T=cells[i].astype(np.float32)
        A=cells[nbr].astype(np.float32)
        em=crop_edge_mask(cells[nbr])
        if not em.any(): continue
        W=align(A, T)
        Aw=warp(A, W)
        em_u8=(em.astype(np.uint8)*255)
        emw=cv2.warpAffine(em_u8,W,(400,400),flags=cv2.INTER_LINEAR|cv2.WARP_INVERSE_MAP,borderValue=0)>64
        body=nd.binary_dilation(T[...,3]>40, iterations=2)
        yy,xx=np.mgrid[0:400,0:400]
        near_edge=(xx>=360)|(yy>=385)|(xx<=5)|(yy<=5)
        place=emw & (Aw[...,3]>30) & ~body & (T[...,3]<80) & near_edge
        if place.sum()<8: continue
        fringe=nd.binary_dilation(place,iterations=1)&(Aw[...,3]>16)&~body&(T[...,3]<100)&near_edge
        place|=fringe
        out=cells[i].copy()
        src=Aw
        write=place & (src[...,3] > out[...,3] + 5)
        if not write.any(): continue
        out[write]=np.clip(src[write],0,255).astype(np.uint8)
        cells[i]=out
        restored.append((i,nbr,int(write.sum())))
    if apply and restored:
        out=np.zeros_like(S)
        for i,cell in enumerate(cells): out[:,i*400:(i+1)*400]=cell
        Image.fromarray(out).save(sp, compress_level=9)
        import hashlib
        jp=f'{G}/{c}/{c}.json'
        js=json.load(open(jp))
        mc=js.get('matte_clean') or {}
        mc['edge_restore']={'frames':[{'i':i,'from':j,'px':p} for i,j,p in restored],
                            'tool':'polish/idle-tease-3 edge_restore.py (gap<=2)'}
        mc['sheet_sha256']=hashlib.sha256(open(sp,'rb').read()).hexdigest()
        js['matte_clean']=mc
        with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
    log[c]={'targets':targets,'restored':restored,'n':len(restored)}
    print(c,'targets',targets,'restored',len(restored),restored, flush=True)
json.dump(log, open('/workspace/lillith/idle3_work/edge_restore_log.json','w'), indent=1)
print('DONE apply' if apply else 'DONE dry')
