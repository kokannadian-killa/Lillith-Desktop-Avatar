set -e
cd /workspace/lillith/wt-polish-idle1; W=/workspace/lillith/idle1_work
C="idle_tease_wrist_tap_pout idle_tease_desk_chin_lean idle_tease_self_hug_tail_swish idle_tease_fan_flustered"
python3 $W/tail.py assets/generated --apply > $W/tail_apply.txt
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json; done > $W/pack1.txt 2>&1
echo DONE > $W/after.done
