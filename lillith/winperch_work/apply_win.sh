set -e
W=/workspace/lillith/winperch_work
C="lonely_perch_lie_along lonely_perch_window_lean lonely_perch_window_peek"
cd /workspace/lillith/wt-polish-winperch
echo "=== polish_win ==="
python3 $W/polish_win.py > $W/polish_win.txt
echo "=== drop --apply ==="
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
echo "=== post-drop fix ==="
python3 $W/post_fix.py > $W/post_drop.txt
echo "=== mfix + edge2 ==="
cd $W
python3 mfix.py $C > mfix_log.txt || true
for c in $C; do
  fr=$(python3 e2sel.py $c || true)
  echo "$c edge2: $fr" >> mfix_log.txt
  [ -n "$fr" ] && python3 edge2.py $c $fr >> mfix_log.txt || true
done
echo "=== post-mfix fix ==="
python3 $W/post_fix.py > $W/post_mfix.txt
echo "=== pack ==="
cd /workspace/lillith/wt-polish-winperch
for c in $C; do
  python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json
done > $W/pack.txt 2>&1
git checkout -- assets/generated/manifest.json
echo DONE > $W/apply_win.done
echo APPLY_WIN_DONE
