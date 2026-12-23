set -e
cd /workspace/lillith/wt-polish-idle2
W=/workspace/lillith/idle2_work
C="idle_tease_jog_in_place idle_tease_hips_huff_stomp idle_tease_ear_cup_bop"
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
python3 $W/mfix.py $C > $W/mfix_log.txt
for c in $C; do
  fr=$(cd $W && python3 e2sel.py $c)
  echo "$c edge2 frames: $fr" >> $W/mfix_log.txt
  [ -n "$fr" ] && python3 $W/edge2.py $c $fr >> $W/mfix_log.txt
done
for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json; done > $W/pack1.txt 2>&1
echo DONE > $W/apply.done
