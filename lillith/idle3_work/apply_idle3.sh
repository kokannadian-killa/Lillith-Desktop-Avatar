set -e
W=/workspace/lillith/idle3_work
C="idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink"
cd /workspace/lillith/wt-polish-idle3
echo "=== edge_restore (collar + heels) ==="
python3 $W/edge_restore.py assets/generated --apply > $W/edge_restore.txt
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
echo "=== pack ==="
cd /workspace/lillith/wt-polish-idle3
for c in $C; do
  python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json
done > $W/pack.txt 2>&1
git checkout -- assets/generated/manifest.json
echo DONE > $W/apply_idle3.done
echo APPLY_IDLE3_DONE
