cd /workspace/lillith/wt-b43
for c in idle_tease_fan_flustered idle_tease_self_hug_tail_swish idle_tease_desk_chin_lean idle_tease_wrist_tap_pout; do
  FQA_OUT=/workspace/lillith/qa43/fqa flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/fringeqa.py qa43 $c assets/generated/$c
done
flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/qa_all.py --white-edge --mp4 assets/generated/idle_tease_fan_flustered assets/generated/idle_tease_self_hug_tail_swish assets/generated/idle_tease_desk_chin_lean assets/generated/idle_tease_wrist_tap_pout
echo VQA $?
