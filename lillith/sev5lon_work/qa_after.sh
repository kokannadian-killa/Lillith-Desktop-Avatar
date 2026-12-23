set -e
W=/workspace/lillith/sev5lon_work
export C="lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention"
cd $W
bash base.sh after
cd /workspace/lillith/wt-polish-sev5lon
python3 $W/mreg.py assets/generated $W/mreg_after.json $C > $W/mreg_after.txt 2>&1
mkdir -p $W/rgcache
RG_CACHE=$W/rgcache python3 tools/matte-clean/regress.py --base c737a5f6 --report $W/regress_after.json $(for c in $C; do echo assets/generated/$c; done) > $W/regress_after.txt 2>&1
# drool continuity vs orig (tight mask): count pale strand px before/after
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
W='/workspace/lillith/sev5lon_work'; G='/workspace/lillith/wt-polish-sev5lon/assets/generated'
ok=True
for c in ['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']:
  O=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
  S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA'))
  n=O.shape[1]//400
  for i in [n//4, n//2, 3*n//4]:
    do=int(drool_mask(O[:,i*400:(i+1)*400]).sum()); ds=int(drool_mask(S[:,i*400:(i+1)*400]).sum())
    # if orig had a real strand, after should keep most of it
    if do>=40 and ds < do*0.5: ok=False; print('DROOL_LOSS',c,i,do,ds)
    else: print('drool',c,i,do,'->',ds)
print('DROOL_CHECK', 'OK' if ok else 'FAIL')
open(f'{W}/drool_check.txt','w').write('OK\n' if ok else 'FAIL\n')
PY
echo DONE > $W/qa_after.done
