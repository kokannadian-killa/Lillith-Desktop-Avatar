cd /workspace/lillith/thpolish_work; G=/workspace/lillith/wt-polish-thirsty1/assets/generated; C="thirsty_bedroom_stare thirsty_fingertip_lip_drag thirsty_heart_lollipop"
python3 drop.py $G $C --apply && \
python3 steps.py $G steps_after_drop.json $C && \
python3 retime2.py $G steps_after_drop.json thirsty_bedroom_stare:174:192:ease thirsty_fingertip_lip_drag:93:100:smooth thirsty_fingertip_lip_drag:128:150:smooth thirsty_fingertip_lip_drag:173:192:smooth && \
python3 mreg.py $G mreg1.json $C
echo FIX1_DONE $?
