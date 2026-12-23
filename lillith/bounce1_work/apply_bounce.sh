set -e
W=/workspace/lillith/bounce1_work
C="blow_kiss_hip_pop body_roll_slow body_roll_to_viewer dance hip_pop_beckon hip_pop_wink hip_sway hip_sway_slow idle_flirt_shy_giggle idle_yawn_stretch tiptoe_bounce"
cd /workspace/lillith/wt-polish-bounce1
echo "=== drop --apply ==="
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
echo "=== mfix + edge2 ==="
cd $W
python3 mfix.py $C > mfix_log.txt || true
for c in $C; do
  fr=$(python3 e2sel.py $c || true)
  echo "$c edge2: $fr" >> mfix_log.txt
  [ -n "$fr" ] && python3 edge2.py $c $fr >> mfix_log.txt || true
done
# update matte_clean note lightly on changed jsons
cd /workspace/lillith/wt-polish-bounce1
python3 - <<'PY'
import json,hashlib,os
G='assets/generated'
C=['blow_kiss_hip_pop','body_roll_slow','body_roll_to_viewer','dance','hip_pop_beckon','hip_pop_wink','hip_sway','hip_sway_slow','idle_flirt_shy_giggle','idle_yawn_stretch','tiptoe_bounce']
for c in C:
  sp=f'{G}/{c}/{c}_sheet.png'; jp=f'{G}/{c}/{c}.json'
  js=json.load(open(jp)); mc=js.get('matte_clean') or {}
  mc['polish']='polish/chest-bounce-1: dropout fill + mfix/edge2 (keep bounce; no retime)'
  mc['sheet_sha256']=hashlib.sha256(open(sp,'rb').read()).hexdigest()
  js['matte_clean']=mc
  with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
  print(c,'json updated')
PY
echo "=== pack ==="
for c in $C; do
  python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json
done > $W/pack.txt 2>&1
git checkout -- assets/generated/manifest.json
echo DONE > $W/apply_bounce.done
echo APPLY_BOUNCE_DONE
