set -e
W=/workspace/lillith/bounce2_work
C="cleavage_beckon chest_press_tease lean_tease lean_forward predator_lean_in kneel_sit_back_beckon bend_forward_wink tease_arms_crossed_lift tease_hipsway_chest_press squeeze_hands_press_tease squeeze_seated_lip_bite squeeze_bent_over_cleavage squeeze_chest_push_shimmy"
cd /workspace/lillith/wt-polish-bounce2
echo "=== pocket_despill ==="
python3 $W/pocket_despill.py $C > $W/pocket_despill.txt
echo "=== drop --apply ==="
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
echo "=== post-drop drool+pocket ==="
python3 $W/pocket_despill.py $C > $W/pocket_despill2.txt
echo "=== mfix + edge2 ==="
cd $W
python3 mfix.py $C > mfix_log.txt || true
for c in $C; do
  fr=$(python3 e2sel.py $c || true)
  echo "$c edge2: $fr" >> mfix_log.txt
  [ -n "$fr" ] && python3 edge2.py $c $fr >> mfix_log.txt || true
done
echo "=== final drool+pocket ==="
python3 $W/pocket_despill.py $C > $W/pocket_despill3.txt
echo "=== pack ==="
cd /workspace/lillith/wt-polish-bounce2
for c in $C; do
  python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json
done > $W/pack.txt 2>&1
git checkout -- assets/generated/manifest.json
# verify forbid untouched
python3 - <<'PY'
import hashlib
G='/workspace/lillith/wt-polish-bounce2/assets/generated'
want=dict(l.strip().split() for l in open('/workspace/lillith/bounce2_work/forbid_sha.txt'))
ok=True
for c,h in want.items():
  cur=hashlib.sha256(open(f'{G}/{c}/{c}_sheet.png','rb').read()).hexdigest()
  if cur!=h:
    print('FORBID_CHANGED',c); ok=False
  else:
    print('forbid_ok',c)
print('FORBID', 'OK' if ok else 'FAIL')
PY
echo DONE > $W/apply_bounce2.done
echo APPLY_BOUNCE2_DONE
