cd /workspace/lillith/thpolish_work; G=/workspace/lillith/wt-polish-thirsty1/assets/generated; C="oops_bikini_tie_catch oops_strap_snap_lean thirsty_pant_lip_bite_lean"
python3 retime2.py $G nsteps_after_drop.json oops_bikini_tie_catch:52:70:smooth oops_strap_snap_lean:131:149:smooth oops_strap_snap_lean:174:182:smooth oops_strap_snap_lean:182:192:ease thirsty_pant_lip_bite_lean:40:58:smooth thirsty_pant_lip_bite_lean:130:148:smooth > nretime.txt && cp retime_log.json nretime_log.json && \
python3 steps.py $G nsteps_after_retime.json $C > nsteps_after_retime.txt && \
python3 mreg.py $G nmreg1.json $C > nmreg1.txt
echo NFIX2_DONE $?
