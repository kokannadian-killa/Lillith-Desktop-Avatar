set -e
cd /workspace/lillith/idle2_work
W=/workspace/lillith/idle2_work
C="idle_tease_jog_in_place idle_tease_hips_huff_stomp idle_tease_ear_cup_bop"
python3 mfix.py $C > mfix_log.txt
for c in $C; do
  fr=$(python3 e2sel.py $c)
  echo "$c edge2 frames: $fr" >> mfix_log.txt
  [ -n "$fr" ] && python3 edge2.py $c $fr >> mfix_log.txt
done
cd /workspace/lillith/wt-polish-idle2
for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json; done > $W/pack1.txt 2>&1
echo DONE > $W/apply2.done
