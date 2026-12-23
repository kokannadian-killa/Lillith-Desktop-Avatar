S=/workspace/lillith/scratch-summer-loco; A=/cursor/stores/user/grok-bot/agents/a6033c8b-b392-4fa9-9edf-92376550968f/assets
while read c h; do f=$(ls $A/$h*.mp4 | head -1); cp "$f" $S/raw/summer__${c}_a.mp4; echo -n "$c $(ffprobe -v error -count_frames -select_streams v -show_entries stream=nb_read_frames,width,height -of csv=p=0 $S/raw/summer__${c}_a.mp4) "; python3 $S/hcheck2.py $S/raw/summer__${c}_a.mp4; done <<EOF
walk_right ba330370ef8bf38d
walk_sassy_right feed6cfb507af87b
walk_saunter_right 14b08473caca1866
walk_skip_right e81741cac96601ff
stalk_prowl_right f2c0d6f055459
run_right b2f5c4d1f21387
strut_right 3e8921686a5aa6db
EOF
