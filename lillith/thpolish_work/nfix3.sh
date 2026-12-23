cd /workspace/lillith/thpolish_work; G=/workspace/lillith/wt-polish-thirsty1/assets/generated; WT=/workspace/lillith/wt-polish-thirsty1; export C="oops_bikini_tie_catch oops_strap_snap_lean thirsty_pant_lip_bite_lean"
python3 fixeat.py oops_bikini_tie_catch 61 63 && python3 fixeat.py oops_strap_snap_lean 136 140 145 148 && python3 fixeat.py thirsty_pant_lip_bite_lean 57 133 137 139 140 141 && \
python3 edge.py $G $C && cp edge_log.json nedge_log.json && \
(cd $WT && for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json || exit 1; done) && \
python3 mreg.py $G nmreg2.json $C && bash base.sh nafter
echo NFIX3_DONE $?
