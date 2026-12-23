#!/bin/bash
# queue2.sh: Ko priority order (dom_*, hungry_lip_lick, predator_lean_in, kneel_pout_beg first), then the rest, then stalk.
while pgrep -f "new_pose.py" >/dev/null; do sleep 15; done
B=/workspace/lillith/scratch-dom/build_one.sh
for ct in dom_beckon_finger:a:121 dom_point_down:c:121 dom_arms_crossed_demand:a:121 hungry_lip_lick:b:121 predator_lean_in:b:121 kneel_pout_beg:c:145 \
          smug_smirk:a:121 tail_wrap_pull:b:121 kiss_then_come_here:a:121 hug_screen_possessive:b:121 soul_contract_sign:a:145 \
          seduce_lean_to_screen_whisper:a:121 seduce_blow_kiss_screen:a:121 seduce_tap_glass:a:121; do
  IFS=: read c t e <<< "$ct"
  [ -f /workspace/lillith/wt-dom-clips/assets/generated/$c/$c.mp4 ] && continue
  $B $c $t 1 $e
done
sed -i 's/^while pgrep.*done$/true/' /workspace/lillith/scratch-dom/stalk.sh
bash /workspace/lillith/scratch-dom/stalk.sh
