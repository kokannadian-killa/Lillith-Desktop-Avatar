#!/bin/bash
# soul_fix.sh: re-key soul_contract_sign without isnet (white key only) and splice frames 50-63 into the matte result.
set -e
V2=/workspace/lillith/assets/generated_v2; WT=/workspace/lillith/wt-dom-clips
cd $WT
/workspace/lillith/memgate.sh python3 tools/video-pipeline/build_clip.py --clip soul_contract_sign --out-name soul_contract_sign_keyed --out-dir /tmp/domrv/soul_keyed \
  --video /workspace/lillith/assets/source/video/soul_contract_sign/soul_contract_sign_v3_a.mp4 --start 1 --stop 145 --step 2 --fps 12 --mode loop --anchor-x 200 --scale 0.54 --center fixed
python3 - <<'PY'
import glob, json
from PIL import Image
V2='/workspace/lillith/assets/generated_v2'; c='soul_contract_sign'
mf=sorted(glob.glob(f'{V2}/{c}/frames/{c}_*.png')); kf=sorted(glob.glob('/tmp/domrv/soul_keyed/frames/*.png'))
assert len(mf)==len(kf)==72, (len(mf),len(kf))
for i in range(50,64):
    Image.open(kf[i]).save(mf[i])
cells=[Image.open(f).convert('RGBA') for f in mf]
sh=Image.new('RGBA',(400*len(cells),400),(0,0,0,0))
for i,im in enumerate(cells): sh.paste(im,(400*i,0))
sh.save(f'{V2}/{c}/{c}_sheet.png')
j=json.load(open(f'{V2}/{c}/{c}.json')); j['matte_note']='frames 50-63: white-key build_clip output (isnet-anime lost the figure in the red spark burst)'
open(f'{V2}/{c}/{c}.json','w').write(json.dumps(j,indent=2)+'\n')
print('spliced 50-63')
PY
python3 tools/video-pipeline/new_pose.py soul_contract_sign --from copy --to pack --allure --tag dom
echo "- $(date '+%m-%d %H:%M') soul_contract_sign: FIX applied - frames 50-63 replaced with white-key build output, sheet rebuilt, copied+registered+packed (soul_fix.sh)" >> $V2/STATUS.md
