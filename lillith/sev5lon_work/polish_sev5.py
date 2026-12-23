"""Polish lonely sev5 clips: matte_clean.clean_cell per frame, restore lip->cleavage drool, optional loop seam blend, drop fill."""
import sys, json, os
import numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/matte-clean')
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/video-pipeline')
import matte_clean as mc
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-sev5lon/assets/generated'
W='/workspace/lillith/sev5lon_work'
CLIPS=sys.argv[1:] or ['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']

def drool_mask(cell):
    """Near-white glossy strand in the central face→cleavage band (not hair, not backdrop rectangle)."""
    rgb=cell[...,:3].astype(np.float32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=200)&(sat<=35)&(a>40)
    # central torso band
    band=np.zeros_like(pale); band[40:280,160:250]=True
    m=pale&band
    # keep thin-ish components (strand), drop huge backdrop boxes
    lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
    for L in range(1,k+1):
        mm=lab==L; s=int(mm.sum())
        ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        if 15<=s<=2500 and h>=20 and w<=40:  # vertical strand-ish
            keep|=mm
    return keep

def close_loop(cells, blend=5, max_seam=22.0):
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
    sp=f'{G}/{c}/{c}_sheet.png'; orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
    S=orig.copy(); n=S.shape[1]//400
    cells=[]; stats=[]; drool_rest=0
    for i in range(n):
        o=orig[:,i*400:(i+1)*400]
        dm=drool_mask(o)
        cleaned,st=mc.clean_cell(o,c)
        # restore drool from original wherever clean removed/changed it
        if dm.any():
            ch=dm & ~np.all(cleaned==o, axis=-1)
            # also if alpha was zeroed on drool px
            ch|=dm & (cleaned[...,3]<o[...,3])
            if ch.any():
                cleaned[ch]=o[ch]; drool_rest+=int(ch.sum())
        cells.append(cleaned); stats.append(st)
    cells, seam0, did=close_loop(cells)
    out=np.zeros_like(orig)
    for i,cell in enumerate(cells):
        out[:,i*400:(i+1)*400]=cell
    Image.fromarray(out).save(sp, compress_level=9)
    # update json matte_clean only (clip json), not manifest
    jp=f'{G}/{c}/{c}.json'
    js=json.load(open(jp))
    import hashlib
    sha=hashlib.sha256(open(sp,'rb').read()).hexdigest()
    js['matte_clean']={'version': mc.VERSION, 'tool': 'tools/matte-clean/matte_clean.py clean_cell (polish/lonely-perch-sev5)',
                       'sheet_sha256': sha, 'source_sha256': hashlib.sha256(open(f'{W}/orig_{c}.png','rb').read()).hexdigest(),
                       'drool_px_restored': drool_rest, 'loop_seam_blend': did, 'seam_l1_before': round(seam0,2)}
    # quality bytes refreshed on pack
    with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
    log[c]=dict(drool_restored=drool_rest, seam_l1=round(seam0,2), loop_blend=did,
                fringe=int(sum(s.get('fringe_px_fixed',0) for s in stats)),
                gap=int(sum(s.get('gap_px_cleared',0) for s in stats)),
                protect=int(sum(s.get('protect_px_restored',0) for s in stats)))
    print(c, log[c], flush=True)
json.dump(log, open(f'{W}/polish_sev5_log.json','w'), indent=1)
