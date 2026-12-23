"""holefill2.py clip [--dry] [--view f1,f2,..]: fill enclosed alpha holes (<=400px, depth>=4) that were OPAQUE in the raw
render (generated_v2) = highlights punched by matte_clean; skip holes ringed mostly by hair (real backdrop gaps)."""
import sys,json,subprocess,numpy as np,cv2
from PIL import Image
from scipy import ndimage as nd
WT='/workspace/lillith/wt-thirsty1'; c=sys.argv[1]; dry='--dry' in sys.argv
view=[int(x) for x in sys.argv[sys.argv.index('--view')+1].split(',')] if '--view' in sys.argv else []
d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'
im=np.array(Image.open(p).convert('RGBA')); raw=np.array(Image.open(f'/workspace/lillith/assets/generated_v2/{c}/{c}_sheet.png').convert('RGBA'))
assert im.shape==raw.shape; N=im.shape[1]//400; S8=np.ones((3,3),bool); log={}; skipped={}; tiles=[]
for i in range(N):
    cell=im[:,i*400:(i+1)*400]; a=cell[...,3]; ra=raw[:,i*400:(i+1)*400,3]
    solid=a>=200; filled=nd.binary_fill_holes(solid); hole=filled&~solid; dep=nd.distance_transform_edt(filled)
    lab,nl=nd.label(hole,S8); fm=np.zeros(a.shape,bool); sm=np.zeros(a.shape,bool)
    for k in range(1,nl+1):
        m=lab==k; s=int(m.sum())
        if s>400 or dep[m].min()<4: continue
        if (ra[m]>=200).mean()<0.9: continue          # was a gap in the raw render too
        u=raw[:,i*400:(i+1)*400,:3][m].astype(int)
        if u.min(1).mean()<200: continue                # dark under raw: not a highlight
        if not ((u.max(1)-u.min(1)).mean()>=16.5 or u.std(0).mean()<30): sm|=m; continue   # flat grey = real backdrop gap
        ring=nd.binary_dilation(m,S8,iterations=3)&~m&(a>200); r=cell[...,:3][ring].astype(float)+1
        hair=((r[:,2]/r[:,0]<0.70)&(r[:,1]/r[:,0]>0.80)&(r[:,0]>170)).mean() if len(r) else 1
        if hair>0.35: sm|=m; continue
        fm|=m
    if fm.any():
        rgb=np.ascontiguousarray(cell[...,:3]); fix=cv2.inpaint(rgb,(fm*255).astype(np.uint8),3,cv2.INPAINT_TELEA)
        if i in view: before=cell.copy()
        cell[fm,:3]=fix[fm]; cell[fm,3]=255; log[i]=int(fm.sum())
    if sm.any(): skipped[i]=int(sm.sum())
    if i in view:
        a2=cell[...,3][...,None]/255; out=(cell[...,:3]*a2+np.array([0,160,0])*(1-a2)).astype(np.uint8)
        o2=out.copy(); o2[fm]=[255,0,255]; o2[sm]=[0,255,255]
        tiles+= [Image.fromarray(o2[60:300,80:320]).resize((360,360)),Image.fromarray(out[60:300,80:320]).resize((360,360))]
print(c,'holefill2 frames',len(log),'px',sum(log.values()),'| skipped(hair-ringed) frames',len(skipped))
if tiles:
    W=Image.new('RGB',(360*len(tiles),360)); [W.paste(t,(j*360,0)) for j,t in enumerate(tiles)]; W.save(f'/workspace/lillith/scratch-thirsty1/review/hf2_{c}.png')
if not dry and log:
    Image.fromarray(im).save(p)
    js=json.load(open(f'{d}/{c}.json')); v=js.get('video'); crf=v.get('crf',16) if isinstance(v,dict) else 16
    subprocess.run([sys.executable,f'{WT}/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest',f'{WT}/assets/generated/manifest.json'],check=True,capture_output=True); print('repacked')
