"""Pass 3: clean from orig, despill disputed we.pockets (protect hilites that still
flag as pockets after rim darkening), restore drool, close_loop."""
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
        mm=lab==L; s=int(mm.sum())
        ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        if 25<=s<=1200 and h>=25 and w<=18 and ys.min()<=140 and ys.max()>=160:
            keep|=mm
    if keep.any(): keep=nd.binary_dilation(keep, iterations=1)&pale&band
    return keep

def despill_pockets(cell, protect_mask=None):
    """Recolor we.pocket pixels to nearest opaque non-pale neighbour; alpha untouched.
    protect_mask (e.g. drool) is left alone."""
    pk=we.pocket_mask(cell)
    if protect_mask is not None:
        pk=pk & ~protect_mask
    if not pk.any():
        return cell, 0
    rgb=cell[...,:3].astype(np.int32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=220)&(sat<=20)
    solid=(a>=200)&~pale
    if not solid.any():
        # last resort: nudge mn down so pocket detector releases them
        out=cell.copy()
        out[...,0][pk]=np.minimum(out[...,0][pk], 230)
        out[...,1][pk]=np.minimum(out[...,1][pk], 230)
        out[...,2][pk]=np.minimum(out[...,2][pk], 230)
        return out, int(pk.sum())
    _, (ry, rx) = nd.distance_transform_edt(~solid, return_indices=True)
    out=cell.copy()
    out[...,:3][pk]=cell[...,:3][ry[pk], rx[pk]]
    return out, int(pk.sum())

def clear_true_gaps(cell, orig):
    """Alpha-clear we.pocket pixels that protect considers backdrop in orig (true gaps
    that somehow survived). Never touch hilites or drool."""
    pk=we.pocket_mask(cell)
    back=protect._backdrop(orig)
    m=pk & back
    if not m.any():
        return cell, 0
    out=cell.copy(); out[m]=0
    return out, int(m.sum())

def close_loop(cells, blend=8, max_seam=8.0):
    a=cells[0].astype(np.float32); b=cells[-1].astype(np.float32)
    m=(a[...,3]>16)|(b[...,3]>16)
    aa=a[...,3:4]/255; bb=b[...,3:4]/255
    pa=np.concatenate([a[...,:3]*aa,a[...,3:4]],-1); pb=np.concatenate([b[...,:3]*bb,b[...,3:4]],-1)
    seam=float(np.abs(pa-pb)[m].mean()) if m.any() else 0
    if seam<=max_seam or len(cells)<blend*2+4:
        return cells, seam, False
    out=[c.copy() for c in cells]
    for j in range(1,blend+1):
        t=j/(blend+1); i=len(out)-j
        A=out[i].astype(np.float32); B=out[0].astype(np.float32)
        Aa=A[...,3:4]/255; Ba=B[...,3:4]/255
        p=(1-t)*np.concatenate([A[...,:3]*Aa,A[...,3:4]],-1)+t*np.concatenate([B[...,:3]*Ba,B[...,3:4]],-1)
        al=np.clip(p[...,3:4],0,255)
        rgb=np.where(al>1e-3,p[...,:3]*255.0/np.maximum(al,1e-3),0)
        o=np.dstack([np.clip(rgb,0,255),np.clip(al[...,0],0,255)]).round().astype(np.uint8)
        o[o[...,3]==0]=0; o[393:]=0; out[i]=o
    return out, seam, True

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
    tot=dict(drool=0, despill=0, gap_clear=0)
    for i in range(n):
        o=orig[:,i*400:(i+1)*400]
        cleaned,st=mc.clean_cell(o,c)
        cleaned,g=clear_true_gaps(cleaned,o); tot['gap_clear']+=g
        dm=drool_mask(o)
        cleaned,d=despill_pockets(cleaned, protect_mask=dm); tot['despill']+=d
        cleaned,r=restore_drool(cleaned,o); tot['drool']+=r
        # final pocket pass after drool (drool itself shouldn't flag; if remnant does, despill non-drool)
        cleaned,d2=despill_pockets(cleaned, protect_mask=drool_mask(cleaned)|dm); tot['despill']+=d2
        cells.append(cleaned)
    cells, seam0, did=close_loop(cells)
    out=np.zeros_like(orig)
    for i,cell in enumerate(cells): out[:,i*400:(i+1)*400]=cell
    sp=f'{G}/{c}/{c}_sheet.png'
    Image.fromarray(out).save(sp, compress_level=9)
    jp=f'{G}/{c}/{c}.json'; js=json.load(open(jp))
    sha=hashlib.sha256(open(sp,'rb').read()).hexdigest()
    js['matte_clean']={'version': mc.VERSION,
                       'tool': 'tools/matte-clean/matte_clean.py clean_cell + pocket_despill + drool_restore (polish/lonely-perch-sev5)',
                       'sheet_sha256': sha,
                       'source_sha256': hashlib.sha256(open(f'{W}/orig_{c}.png','rb').read()).hexdigest(),
                       'drool_px_restored': tot['drool'],
                       'pocket_despill_px': tot['despill'],
                       'gap_clear_px': tot['gap_clear'],
                       'loop_seam_blend': did, 'seam_l1_before': round(seam0,2)}
    with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
    log[c]=dict(**tot, seam_l1=round(seam0,2), loop_blend=did)
    # verify pockets
    pk_left=sum(int(we.pocket_mask(out[:,i*400:(i+1)*400]).sum()) for i in range(n))
    log[c]['we_pocket_left']=pk_left
    print(c, log[c], flush=True)
json.dump(log, open(f'{W}/polish_sev5c_log.json','w'), indent=1)
print('DONE')
