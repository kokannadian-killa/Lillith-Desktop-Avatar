"""Despill/clear we.pockets with drool protect. No full re-clean (keep bounce)."""
import sys, json, hashlib
import numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-bounce2/tools/matte-clean'); import protect
sys.path.insert(0,'/workspace/lillith/wt-polish-bounce2/tools/video-pipeline'); import white_edge as we
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-bounce2/assets/generated'
W='/workspace/lillith/bounce2_work'
CLIPS=sys.argv[1:]

def drool_mask(cell):
    rgb=cell[...,:3].astype(np.float32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=210)&(sat<=40)&(a>60)
    band=np.zeros_like(pale); band[55:250,175:235]=True
    m=pale&band
    lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
    for L in range(1,k+1):
        mm=lab==L; s=int(mm.sum())
        if s<25: continue
        ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        if 25<=s<=1200 and h>=25 and w<=18 and ys.min()<=140 and ys.max()>=160: keep|=mm
    if keep.any(): keep=nd.binary_dilation(keep, iterations=1)&pale&band
    return keep

def tint_drool_nw(cell, dm):
    if dm is None or not dm.any(): return cell, 0
    rgb=cell[...,:3].astype(np.int32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pure=dm&(mn>=236)&(sat<=12)&(a>=128)
    if not pure.any(): return cell, 0
    out=cell.copy()
    for ch in range(3): out[...,ch][pure]=np.minimum(out[...,ch][pure], 233)
    return out, int(pure.sum())

log={}
for c in CLIPS:
    orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
    sp=f'{G}/{c}/{c}_sheet.png'
    S=np.asarray(Image.open(sp).convert('RGBA')).copy()
    n=S.shape[1]//400
    tot=dict(despill=0,clear=0,drool=0,tint=0)
    for i in range(n):
        o=orig[:,i*400:(i+1)*400]
        cur=S[:,i*400:(i+1)*400]
        dm=drool_mask(o)
        # restore drool if eaten
        if dm.any():
            ch=dm & ((cur[...,3]<o[...,3]-5) | (np.abs(cur.astype(int)-o.astype(int)).max(-1)>25))
            if ch.any(): cur[ch]=o[ch]; tot['drool']+=int(ch.sum())
        dm2=drool_mask(cur)|dm
        cur,t=tint_drool_nw(cur, dm2); tot['tint']+=t
        pk=we.pocket_mask(cur)
        if dm2 is not None: pk=pk & ~dm2
        if pk.any():
            back=protect._backdrop(o)
            cm=pk&back; dm_=pk&~back
            if cm.any(): cur[cm]=0; tot['clear']+=int(cm.sum())
            if dm_.any():
                a=cur[...,3]; rgb=cur[...,:3].astype(np.int32)
                mn=rgb.min(-1); sat=rgb.max(-1)-mn
                pale=(mn>=220)&(sat<=20); solid=(a>=200)&~pale
                if solid.any():
                    _, (ry,rx)=nd.distance_transform_edt(~solid, return_indices=True)
                    cur[...,:3][dm_]=cur[...,:3][ry[dm_], rx[dm_]]
                else:
                    for ch in range(3): cur[...,ch][dm_]=np.minimum(cur[...,ch][dm_], 230)
                tot['despill']+=int(dm_.sum())
        S[:,i*400:(i+1)*400]=cur
    Image.fromarray(S).save(sp, compress_level=9)
    jp=f'{G}/{c}/{c}.json'; js=json.load(open(jp))
    mc=js.get('matte_clean') or {}
    mc['polish']='polish/chest-bounce-2: pocket_despill + drool_protect + dropout/mfix (keep bounce)'
    mc['sheet_sha256']=hashlib.sha256(open(sp,'rb').read()).hexdigest()
    mc['pocket_despill_px']=tot['despill']; mc['pocket_clear_px']=tot['clear']
    mc['drool_px_restored']=tot['drool']; mc['drool_nw_tint_px']=tot['tint']
    js['matte_clean']=mc
    with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
    pk_left=sum(int(we.pocket_mask(S[:,i*400:(i+1)*400]).sum()) for i in range(n))
    log[c]=dict(**tot, we_pocket_left=pk_left)
    print(c, log[c], flush=True)
json.dump(log, open(f'{W}/pocket_despill_log.json','w'), indent=1)
print('DONE')
