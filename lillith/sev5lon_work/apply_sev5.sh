set -e
W=/workspace/lillith/sev5lon_work
C="lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention"
cd /workspace/lillith/wt-polish-sev5lon
python3 $W/polish_sev5.py $C > $W/polish_sev5.txt
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
# re-protect drool after drop
python3 - <<'PY'
import numpy as np
from PIL import Image
from scipy import ndimage as nd
import sys
sys.path.insert(0,'/workspace/lillith/sev5lon_work')
# reuse drool_mask by exec
exec(open('/workspace/lillith/sev5lon_work/polish_sev5.py').read().split('log={}')[0])
G='/workspace/lillith/wt-polish-sev5lon/assets/generated'; W='/workspace/lillith/sev5lon_work'
for c in ['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']:
  sp=f'{G}/{c}/{c}_sheet.png'; orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
  S=np.asarray(Image.open(sp).convert('RGBA')).copy(); n=S.shape[1]//400; nrest=0
  for i in range(n):
    o=orig[:,i*400:(i+1)*400]; dm=drool_mask(o)
    if not dm.any(): continue
    cur=S[:,i*400:(i+1)*400]
    ch=dm & ((cur[...,3]<o[...,3]) | ~np.all(cur==o,-1))
    # only restore if pale still intended
    if ch.any(): cur[ch]=o[ch]; nrest+=int(ch.sum())
  Image.fromarray(S).save(sp, compress_level=9); print(c,'post-drop drool restored',nrest)
PY
cd $W
python3 mfix.py $C > mfix_log.txt || true
for c in $C; do
  fr=$(python3 e2sel.py $c || true)
  echo "$c edge2: $fr" >> mfix_log.txt
  [ -n "$fr" ] && python3 edge2.py $c $fr >> mfix_log.txt || true
done
cd /workspace/lillith/wt-polish-sev5lon
for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json; done > $W/pack1.txt 2>&1
echo DONE > $W/apply.done
