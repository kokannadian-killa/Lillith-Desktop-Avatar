cd /workspace/lillith/thpolish_work; WT=/workspace/lillith/wt-polish-thirsty1; G=$WT/assets/generated; C="thirsty_bedroom_stare thirsty_fingertip_lip_drag thirsty_heart_lollipop"
python3 fixeat.py thirsty_fingertip_lip_drag 131 133 && python3 edge.py $G $C && \
(cd $WT && for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json | tail -1; done) && \
python3 mreg.py $G mreg2.json $C && bash base.sh after
echo FIX2_DONE $?
