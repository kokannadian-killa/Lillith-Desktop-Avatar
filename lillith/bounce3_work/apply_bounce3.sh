set -e
W=/workspace/lillith/bounce3_work
WT=/workspace/lillith/wt-polish-bounce3
C="idle_a idle_b idle_flirt_hip_lean idle_flirt_lip_bite idle_flirt_look_away hair_twirl_lip_bite lean_doorframe_smolder idle_flirt_pigtail_twirl"
cd $WT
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
# update matte_clean polish note + sheet_sha256
cd $WT
python3 - <<'PY'
import json,hashlib
G='assets/generated'
C=['idle_a','idle_b','idle_flirt_hip_lean','idle_flirt_lip_bite','idle_flirt_look_away','hair_twirl_lip_bite','lean_doorframe_smolder','idle_flirt_pigtail_twirl']
for c in C:
  sp=f'{G}/{c}/{c}_sheet.png'; jp=f'{G}/{c}/{c}.json'
  js=json.load(open(jp)); mc=js.get('matte_clean') or {}
  mc['polish']='polish/chest-bounce-3: dropout fill + mfix/edge2 (keep bounce; no retime; gentle on look_away; keep holefill on lean_doorframe_smolder; pig/hip/tail untouched on pigtail_twirl)'
  mc['sheet_sha256']=hashlib.sha256(open(sp,'rb').read()).hexdigest()
  js['matte_clean']=mc
  with open(jp,'w') as f: json.dump(js,f,indent=2); f.write('\n')
  print(c,'json updated fps',js.get('fps'),'frames',js.get('frame_count'))
PY
echo "=== pack ==="
for c in $C; do
  python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json
done > $W/pack.txt 2>&1
# restore manifest if pack touched it
git checkout -- assets/generated/manifest.json assets/generated/manifest.toml 2>/dev/null || true
git checkout -- assets/generated/manifest.json 2>/dev/null || true
# verify fps/frame_count unchanged
python3 - <<'PY'
import json
exp={'idle_a':(11.0,72),'idle_b':(9.0,36),'idle_flirt_hip_lean':(12.0,47),'idle_flirt_lip_bite':(12.0,47),'idle_flirt_look_away':(12.0,47),'hair_twirl_lip_bite':(12.0,60),'lean_doorframe_smolder':(12.0,60),'idle_flirt_pigtail_twirl':(12.0,59)}
for c,(ef,en) in exp.items():
  js=json.load(open(f'assets/generated/{c}/{c}.json'))
  ok=js.get('fps')==ef and js.get('frame_count')==en
  print(c,'fps',js.get('fps'),'n',js.get('frame_count'),'OK' if ok else 'CHANGED')
  if not ok: raise SystemExit('fps/frame_count changed')
PY
echo DONE > $W/apply_bounce3.done
echo APPLY_BOUNCE3_DONE
