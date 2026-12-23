cd /workspace/lillith/wt-b43
for c in idle_tease_jog_in_place idle_tease_hips_huff_stomp idle_tease_ear_cup_bop; do
  FQA_OUT=/workspace/lillith/qa43/fqa flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/fringeqa.py qa43 $c assets/generated/$c
done
flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/qa_all.py --white-edge --mp4 assets/generated/idle_tease_jog_in_place assets/generated/idle_tease_hips_huff_stomp assets/generated/idle_tease_ear_cup_bop
echo VQA $?
