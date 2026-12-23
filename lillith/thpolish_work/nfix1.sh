cd /workspace/lillith/thpolish_work; G=/workspace/lillith/wt-polish-thirsty1/assets/generated; C="oops_bikini_tie_catch oops_strap_snap_lean thirsty_pant_lip_bite_lean"
python3 drop.py $G $C --apply > ndrop_apply.txt && cp drop_apply.json ndrop_apply.json && python3 steps.py $G nsteps_after_drop.json $C > nsteps_after_drop.txt
echo NFIX1_DONE $?
