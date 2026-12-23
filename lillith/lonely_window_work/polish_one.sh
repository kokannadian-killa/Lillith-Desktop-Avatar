#!/bin/bash
set -euo pipefail
CLIP=$1
WT=/workspace/lillith/wt-lonely-window
V2=/workspace/lillith/assets/generated_v2
RAW=/workspace/lillith/lonely_window_work/raw
REV=/workspace/lillith/lonely_window_work/review
export LILLITH_V2=$V2 LILLITH_SRC_VIDEO=/workspace/lillith/assets/source/video LILLITH_ASSETS=/workspace/lillith/assets
echo "=== polish $CLIP $(date) ==="
python3 /workspace/lillith/lonely_window_work/measure_seat.py "$CLIP"
python3 /workspace/lillith/lonely_window_work/tag_clip.py "$CLIP"
python3 - "$CLIP" <<'PY'
import json,os,sys
clip=sys.argv[1]
p=f"{os.environ['LILLITH_V2']}/{clip}/{clip}.json"
j=json.load(open(p)); j['seat_y']=240; j['severity']=5; j['system']=False
tags=set(j.get('tags') or []); tags.update(['baked_motion','lonely_idle','variant_of:perch_sit']); j['tags']=sorted(tags)
json.dump(j, open(p,'w'), indent=1); print('seat', j.get('seat_y'), j.get('seat_x_range'), j.get('feet_lowest_y'))
PY
bash /workspace/lillith/lonely_window_work/pack_register.sh "$CLIP"
python3 - "$CLIP" <<'PY'
import sys, numpy as np
from PIL import Image
from pathlib import Path
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-lonely-window/tools/matte-clean')
import matte_clean as mc
Image.MAX_IMAGE_PIXELS=None
clip=sys.argv[1]
repo=Path(f'/workspace/lillith/wt-lonely-window/assets/generated/{clip}/{clip}_sheet.png')
v2=Path(f'/workspace/lillith/assets/generated_v2/{clip}/{clip}_sheet.png')
bak=Path(f'/workspace/lillith/lonely_window_work/review/orig_{clip}_sheet.png')
if not bak.exists(): bak.write_bytes(repo.read_bytes())
S=np.asarray(Image.open(repo).convert('RGBA')).copy(); bakA=np.asarray(Image.open(bak).convert('RGBA'))
n=S.shape[1]//400; tot={}
for i in range(n):
  cell=S[:,i*400:(i+1)*400].copy()
  cleaned,st=mc.clean_cell(cell, clip)
  a=cleaned[:,:,3]; solid=a>32; filled=nd.binary_fill_holes(solid); hole=filled&~solid
  if hole.any():
    _,(ry,rx)=nd.distance_transform_edt(~solid, return_indices=True)
    cleaned[hole,:3]=cleaned[ry[hole],rx[hole],:3]; cleaned[hole,3]=255
    st=dict(st); st['holes']=int(hole.sum())
  o=bakA[:,i*400:(i+1)*400]
  rgb=o[...,:3].astype(np.float32); a=o[...,3]
  mn=rgb.min(-1); sat=rgb.max(-1)-mn
  pale=(mn>=200)&(sat<=35)&(a>40)
  band=np.zeros_like(pale); band[40:280,160:250]=True
  m=pale&band
  lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
  for L in range(1,k+1):
    mm=lab==L; s=int(mm.sum());
    if s==0: continue
    ys,xs=np.nonzero(mm); h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
    if 15<=s<=2500 and h>=20 and w<=40: keep|=mm
  if keep.any():
    ch=keep & (~np.all(cleaned==o,axis=-1)|(cleaned[...,3]<o[...,3]))
    cleaned[ch]=o[ch]
  cleaned[393:]=0
  S[:,i*400:(i+1)*400]=cleaned
  for kk,v in st.items():
    if isinstance(v,(int,float)): tot[kk]=tot.get(kk,0)+v
print('matte totals keys', list(tot)[:6])
Image.fromarray(S).save(repo, compress_level=9)
Image.fromarray(S).save(v2, compress_level=9)
for d in [repo.parent/'frames', v2.parent/'frames']:
  if d.exists():
    for i in range(n): Image.fromarray(S[:,i*400:(i+1)*400]).save(d/f'{i:04d}.png')
PY
cd $WT/tools/video-pipeline
python3 pack_mp4.py $WT/assets/generated/$CLIP --force --crf 16 --manifest $WT/assets/generated/manifest.json
python3 - "$CLIP" <<'PY'
import json,sys
WT='/workspace/lillith/wt-lonely-window'; CLIP=sys.argv[1]
j=json.load(open(f'{WT}/assets/generated/{CLIP}/{CLIP}.json'))
j['severity']=5; j['system']=False; j['seat_y']=240
tags=set(j.get('tags') or []); tags.update(['baked_motion','lonely_idle','variant_of:perch_sit']); j['tags']=sorted(tags)
json.dump(j, open(f'{WT}/assets/generated/{CLIP}/{CLIP}.json','w'), indent=1)
man=json.load(open(f'{WT}/assets/generated/manifest.json'))
e=next(a for a in man['animations'] if a['name']==CLIP)
for k in ['frame_count','fps','severity','seat_y','seat_x_range','feet_lowest_y','tags','scale','loop','baseline_y','anchor']:
  if k in j: e[k]=j[k]
e['seat_y']=240
e.update({'video':f'{CLIP}/{CLIP}.mp4','sheet':f'{CLIP}/{CLIP}_sheet.png','manifest':f'{CLIP}/{CLIP}.json','dir':f'{CLIP}/','placeholder':False,'source':'grok-imagine-video','canvas_compliant':True})
man['animations']=sorted(man['animations'], key=lambda a:a['name'])
json.dump(man, open(f'{WT}/assets/generated/manifest.json','w'), indent=1)
print('final', CLIP, e['frame_count'], e['severity'], e['seat_y'], e.get('seat_x_range'), e['tags'])
PY
mkdir -p $WT/assets/source/video/$CLIP
cp -f $RAW/${CLIP}_v3_a.mp4 $WT/assets/source/video/$CLIP/
cd $WT
python3 tools/video-pipeline/qa_all.py --white-edge --mp4 assets/generated/$CLIP 2>&1 | tee /workspace/lillith/lonely_window_work/logs/qa_$CLIP.log | tail -5
FQA_ALL=1 FQA_OUT=$REV/fq_$CLIP python3 tools/video-pipeline/fringeqa.py sitperch $CLIP assets/generated/$CLIP 2>&1 | tee $REV/fq_${CLIP}.json | python3 -c "import sys,json; d=json.load(sys.stdin); print('fringeqa',d['verdict'],'white',d['max_white_any_frame'],'rim',d['max_light_rim_any_frame'],'pocket',d['max_pocket_any_frame'])"
echo "=== polish done $CLIP ==="
