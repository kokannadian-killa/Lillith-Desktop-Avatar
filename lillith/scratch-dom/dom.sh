while pgrep -f "bash seduce.sh" >/dev/null; do sleep 10; done
B=/workspace/lillith/scratch-dom/build_one.sh
for ct in dom_beckon_finger:a:121 dom_point_down:c:121 dom_arms_crossed_demand:a:121 smug_smirk:a:121 hungry_lip_lick:b:121 predator_lean_in:b:121 tail_wrap_pull:b:121 kiss_then_come_here:a:121 hug_screen_possessive:b:121 kneel_pout_beg:c:145 soul_contract_sign:a:145; do
  IFS=: read c t e <<< "$ct"
  [ -f /workspace/lillith/wt-dom-clips/assets/generated/$c/$c.mp4 ] && continue
  $B $c $t 1 $e
done
