"""Re-clean from orig with tight drool protect + loop blend."""
import sys, json, hashlib
import numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/matte-clean')
import matte_clean as mc
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-sev5lon/assets/generated'
W='/workspace/lillith/sev5lon_work'
CLIPS=['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']

def drool_mask(cell):
    rgb=cell[...,:3].astype(np.float32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=210)&(sat<=40)&(a>60)
    band=np.zeros_like(pale); band[55:250,175:235]=True  # mouth→cleavage column
    m=pale&band
    lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
    for L in range(1,k+1):
        mm=lab==L; s=int(mm.sum())
        ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        # must be a vertical strand touching upper chest/mouth
        if 25<=s<=1200 and h>=25 and w<=18 and ys.min()<=140 and ys.max()>=160:
            keep|=mm
    # dilate 1px so highlight fringe returns too
    if keep.any(): keep=nd.binary_dilation(keep, iterations=1)&pale&band
    return keep

def close_loop(cells, blend=6, max_seam=20.0):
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

log={}
for c in CLIPS:
    orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
    n=orig.shape[1]//400; cells=[]; drool_rest=0
    for i in range(n):
        o=orig[:,i*400:(i+1)*400]
        dm=drool_mask(o)
        cleaned,st=mc.clean_cell(o,c)
        if dm.any():
            ch=dm & ((cleaned[...,3]<o[...,3]-5) | (np.abs(cleaned.astype(int)-o.astype(int)).max(-1)>25))
            if ch.any():
                cleaned[ch]=o[ch]; drool_rest+=int(ch.sum())
        cells.append(cleaned)
    cells, seam0, did=close_loop(cells)
    out=np.zeros_like(orig)
    for i,cell in enumerate(cells): out[:,i*400:(i+1)*400]=cell
    sp=f'{G}/{c}/{c}_sheet.png'
    Image.fromarray(out).save(sp, compress_level=9)
    jp=f'{G}/{c}/{c}.json'; js=json.load(open(jp))
    sha=hashlib.sha256(open(sp,'rb').read()).hexdigest()
    js['matte_clean']={'version': mc.VERSION, 'tool': 'tools/matte-clean/matte_clean.py clean_cell (polish/lonely-perch-sev5)',
                       'sheet_sha256': sha,
                       'source_sha256': hashlib.sha256(open(f'{W}/orig_{c}.png','rb').read()).hexdigest(),
                       'drool_px_restored': drool_rest, 'loop_seam_blend': did, 'seam_l1_before': round(seam0,2)}
    with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
    log[c]=dict(drool_restored=drool_rest, seam_l1=round(seam0,2), loop_blend=did)
    print(c, log[c], flush=True)
json.dump(log, open(f'{W}/polish_sev5b_log.json','w'), indent=1)
