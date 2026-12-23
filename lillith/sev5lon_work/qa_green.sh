set -e
W=/workspace/lillith/sev5lon_work
C="lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention"
cd /workspace/lillith/wt-polish-sev5lon
python3 $W/an.py assets/generated $C > $W/an_after.txt
python3 $W/steps.py assets/generated $W/steps_after.json $C > $W/steps_after.txt
python3 $W/drop.py assets/generated $C > $W/drop_after.txt
for c in $C; do FQA_ALL=1 FQA_OUT=$W/fq python3 /workspace/lillith/scratch-fringeqa/fringeqa.py thpolish $c assets/generated/$c | tail -1 > $W/fq_after_$c.json; done
python3 tools/video-pipeline/qa_all.py --white-edge --mp4 $(for c in $C; do echo assets/generated/$c; done) > $W/we_after.txt 2>&1
python3 $W/mreg.py assets/generated $W/mreg_after.json $C > $W/mreg_after.txt 2>&1 || true
mkdir -p $W/rgcache
RG_CACHE=$W/rgcache python3 tools/matte-clean/regress.py --base c737a5f6 --report $W/regress_after.json $(for c in $C; do echo assets/generated/$c; done) > $W/regress_after.txt 2>&1 || true
python3 - <<'PY'
import numpy as np
from PIL import Image
from scipy import ndimage as nd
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
    return keep
W="/workspace/lillith/sev5lon_work"; G="/workspace/lillith/wt-polish-sev5lon/assets/generated"
ok=True; lines=[]
for c in ["lonely_perch_kick_feet_tease","lonely_perch_leg_cross_tease","lonely_perch_over_shoulder","lonely_sit_edge_lean_attention"]:
  O=np.asarray(Image.open(f"{W}/orig_{c}.png").convert("RGBA"))
  S=np.asarray(Image.open(f"{G}/{c}/{c}_sheet.png").convert("RGBA"))
  n=O.shape[1]//400
  lost=0
  for i in range(n):
    do=int(drool_mask(O[:,i*400:(i+1)*400]).sum()); ds=int(drool_mask(S[:,i*400:(i+1)*400]).sum())
    if do>=40 and ds < do*0.5:
      ok=False; lost+=1; lines.append(f"DROOL_LOSS {c} f{i} {do}->{ds}")
  lines.append(f"drool_summary {c} lost_frames={lost}")
lines.append("DROOL_CHECK " + ("OK" if ok else "FAIL"))
open(f"{W}/drool_check.txt","w").write("\n".join(lines)+"\n")
print("\n".join(lines))
PY
# summary
python3 - <<'PY'
import json,glob
print('=== FQ ===')
for f in sorted(glob.glob('/workspace/lillith/sev5lon_work/fq_after_*.json')):
  d=json.load(open(f))
  print(d['clip'], d['verdict'], 'w',d.get('white_px'),'rim',d.get('light_rim_px'),'maxp',d.get('max_pocket_any_frame'),'maxw',d.get('max_white_any_frame'))
print('=== WE ===')
print(open('/workspace/lillith/sev5lon_work/we_after.txt').read())
print('=== DROOL ===')
print(open('/workspace/lillith/sev5lon_work/drool_check.txt').read())
print('=== REGRESS ===')
print(open('/workspace/lillith/sev5lon_work/regress_after.txt').read()[-1500:] if open('/workspace/lillith/sev5lon_work/regress_after.txt').read() else 'missing')
PY
echo QA_GREEN_DONE > $W/qa_green.done
