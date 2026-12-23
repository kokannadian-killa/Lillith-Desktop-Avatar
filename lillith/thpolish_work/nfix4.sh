cd /workspace/lillith/thpolish_work; WT=/workspace/lillith/wt-polish-thirsty1; export C="${C:-oops_bikini_tie_catch oops_strap_snap_lean thirsty_pant_lip_bite_lean}"
python3 mfix.py $C && (cd $WT && for c in $C; do python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json || exit 1; done) && \
for c in $C; do FQA_ALL=1 FQA_OUT=fq python3 /workspace/lillith/scratch-fringeqa/fringeqa.py thpolish $c $WT/assets/generated/$c | tail -1 > fq_m_$c.json; done
echo NFIX4_DONE $?
