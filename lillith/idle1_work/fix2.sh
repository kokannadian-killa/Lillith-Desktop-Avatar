set -e
cd /workspace/lillith/wt-polish-idle1; W=/workspace/lillith/idle1_work; cd $W
C="idle_tease_wrist_tap_pout idle_tease_desk_chin_lean idle_tease_self_hug_tail_swish idle_tease_fan_flustered"
python3 revert.py idle_tease_self_hug_tail_swish 37 > fix2_log.txt
python3 /workspace/lillith/wt-polish-idle1/tools/video-pipeline/pack_mp4.py /workspace/lillith/wt-polish-idle1/assets/generated/idle_tease_self_hug_tail_swish --force --manifest /workspace/lillith/wt-polish-idle1/assets/generated/manifest.json >> fix2_log.txt 2>&1
python3 mfix.py $C >> fix2_log.txt
for c in $C; do fr=$(python3 e2sel.py $c); echo "$c edge2 frames: $fr" >> fix2_log.txt; [ -n "$fr" ] && python3 edge2.py $c $fr >> fix2_log.txt; done
cd /workspace/lillith/wt-polish-idle1
for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json; done >> $W/fix2_log.txt 2>&1
echo DONE > $W/fix2.done
