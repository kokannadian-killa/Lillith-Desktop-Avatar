set -e
cd /workspace/lillith/drool1_work
export C=thirsty_pant_drool_lean
bash base.sh after
cd /workspace/lillith/wt-polish-drool1
python3 /workspace/lillith/drool1_work/mreg.py assets/generated /workspace/lillith/drool1_work/mreg_after.json $C > /workspace/lillith/drool1_work/mreg_after.txt 2>&1
mkdir -p /workspace/lillith/drool1_work/rgcache
RG_CACHE=/workspace/lillith/drool1_work/rgcache python3 tools/matte-clean/regress.py --base af1e92b4 --report /workspace/lillith/drool1_work/regress_after.json assets/generated/$C > /workspace/lillith/drool1_work/regress_after.txt 2>&1
# strand still present vs predrool
python3 - <<'PY'
from PIL import Image; import numpy as np
CUR=np.asarray(Image.open('assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean_sheet.png').convert('RGBA'))
PRE=np.asarray(Image.open('/workspace/lillith/scratch-drool1/predrool_sheet.png').convert('RGBA'))
ORIG=np.asarray(Image.open('/workspace/lillith/drool1_work/orig_thirsty_pant_drool_lean.png').convert('RGBA'))
ok=True
for i in [12,24,60,100,140,151]:
    d_now=int((np.abs(CUR[:,i*400:(i+1)*400].astype(int)-PRE[:,i*400:(i+1)*400].astype(int)).max(-1)>10).sum())
    d_orig=int((np.abs(ORIG[:,i*400:(i+1)*400].astype(int)-PRE[:,i*400:(i+1)*400].astype(int)).max(-1)>10).sum())
    # strand px count should stay within ~10% of orig
    if d_orig>20 and abs(d_now-d_orig)/d_orig>0.15: ok=False; print('STRAND_REGRESS',i,d_orig,d_now)
    else: print('strand_ok',i,d_orig,'->',d_now)
print('STRAND_CONTINUITY', 'OK' if ok else 'FAIL')
open('/workspace/lillith/drool1_work/strand_check.txt','w').write('OK\n' if ok else 'FAIL\n')
PY
echo DONE > /workspace/lillith/drool1_work/qa_after.done
