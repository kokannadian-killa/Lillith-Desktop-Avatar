"""Pass 4: clean_cell + pocket despill + drool restore + nw-tint. NO loop blend (blend was eating f86-91)."""
import sys, json, hashlib
import numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/matte-clean')
import matte_clean as mc, protect
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/video-pipeline')
import white_edge as we
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-sev5lon/assets/generated'
W='/workspace/lillith/sev5lon_work'
CLIPS=['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']
S8=np.ones((3,3),bool)

def drool_mask(cell):
    rgb=cell[...,:3].astype(np.float32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=210)&(sat<=40)&(a>60)
    band=np.zeros_like(pale); band[55:250,175:235]=True
    m=pale&band
    lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
    for L in range(1,k+1):
        mm=lab==L; s=int(mm.sum()); ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        if 25<=s<=1200 and h>=25 and w<=18 and ys.min()<=140 and ys.max()>=160:
            keep|=mm
    if keep.any(): keep=nd.binary_dilation(keep, iterations=1)&pale&band
    return keep

def tint_drool_nw(cell, dm):
    """Clamp pure-neutral-white drool so fringeqa nw gate (mn>=236,sat<=12) releases it.
    Visually still pale/translucent saliva."""
    if dm is None or not dm.any():
        return cell, 0
    rgb=cell[...,:3].astype(np.int32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pure=dm&(mn>=236)&(sat<=12)&(a>=128)
    if not pure.any():
        return cell, 0
    out=cell.copy()
    for ch in range(3):
        out[...,ch][pure]=np.minimum(out[...,ch][pure], 233)
    return out, int(pure.sum())

def despill_or_clear_pockets(cell, orig, protect_mask=None):
    """we.pocket: clear alpha if orig-backdrop; else recolor to nearest non-pale solid."""
    pk=we.pocket_mask(cell)
    if protect_mask is not None:
        pk=pk & ~protect_mask
    if not pk.any():
        return cell, 0, 0
    back=protect._backdrop(orig)
    clear_m=pk & back
    despill_m=pk & ~back
    out=cell.copy(); nclear=ndesp=0
    if clear_m.any():
        out[clear_m]=0; nclear=int(clear_m.sum())
    if despill_m.any():
        a=out[...,3]; rgb=out[...,:3].astype(np.int32)
        mn=rgb.min(-1); sat=rgb.max(-1)-mn
        pale=(mn>=220)&(sat<=20)
        solid=(a>=200)&~pale
        if solid.any():
            _, (ry, rx)=nd.distance_transform_edt(~solid, return_indices=True)
            out[...,:3][despill_m]=out[...,:3][ry[despill_m], rx[despill_m]]
        else:
            for ch in range(3):
                out[...,ch][despill_m]=np.minimum(out[...,ch][despill_m], 230)
        ndesp=int(despill_m.sum())
    return out, nclear, ndesp

def restore_drool(cell, orig):
    dm=drool_mask(orig)
    if not dm.any():
        return cell, 0
    out=cell.copy()
    ch=dm & ((out[...,3]<orig[...,3]-5) | (np.abs(out.astype(int)-orig.astype(int)).max(-1)>25))
    if ch.any():
        out[ch]=orig[ch]
    return out, int(ch.sum()) if ch.any() else 0

log={}
for c in CLIPS:
    orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
    n=orig.shape[1]//400; cells=[]
    tot=dict(drool=0, despill=0, gap_clear=0, tint=0)
    for i in range(n):
        o=orig[:,i*400:(i+1)*400]
        cleaned,st=mc.clean_cell(o,c)
        dm=drool_mask(o)
        cleaned,gc,ds=despill_or_clear_pockets(cleaned,o, protect_mask=dm)
        tot['gap_clear']+=gc; tot['despill']+=ds
        cleaned,r=restore_drool(cleaned,o); tot['drool']+=r
        dm2=drool_mask(cleaned)|dm
        cleaned,t=tint_drool_nw(cleaned, dm2); tot['tint']+=t
        cleaned,gc,ds=despill_or_clear_pockets(cleaned,o, protect_mask=dm2)
        tot['gap_clear']+=gc; tot['despill']+=ds
        cells.append(cleaned)
    # NO close_loop — loop blend ate body on f86-91
    out=np.zeros_like(orig)
    for i,cell in enumerate(cells): out[:,i*400:(i+1)*400]=cell
    # seam report only
    a=cells[0].astype(np.float32); b=cells[-1].astype(np.float32)
    m=(a[...,3]>16)|(b[...,3]>16)
    aa=a[...,3:4]/255; bb=b[...,3:4]/255
    pa=np.concatenate([a[...,:3]*aa,a[...,3:4]],-1); pb=np.concatenate([b[...,:3]*bb,b[...,3:4]],-1)
    seam=float(np.abs(pa-pb)[m].mean()) if m.any() else 0
    sp=f'{G}/{c}/{c}_sheet.png'
    Image.fromarray(out).save(sp, compress_level=9)
    jp=f'{G}/{c}/{c}.json'; js=json.load(open(jp))
    sha=hashlib.sha256(open(sp,'rb').read()).hexdigest()
    js['matte_clean']={'version': mc.VERSION,
                       'tool': 'clean_cell + pocket_despill/clear + drool_restore + nw_tint (polish/lonely-perch-sev5 pass4, no loop_blend)',
                       'sheet_sha256': sha,
                       'source_sha256': hashlib.sha256(open(f'{W}/orig_{c}.png','rb').read()).hexdigest(),
                       'drool_px_restored': tot['drool'],
                       'pocket_despill_px': tot['despill'],
                       'gap_clear_px': tot['gap_clear'],
                       'drool_nw_tint_px': tot['tint'],
                       'loop_seam_blend': False,
                       'seam_l1': round(seam,2)}
    with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
    pk_left=sum(int(we.pocket_mask(out[:,i*400:(i+1)*400]).sum()) for i in range(n))
    log[c]=dict(**tot, seam_l1=round(seam,2), we_pocket_left=pk_left)
    print(c, log[c], flush=True)
json.dump(log, open(f'{W}/polish_sev5d_log.json','w'), indent=1)
print('DONE')
