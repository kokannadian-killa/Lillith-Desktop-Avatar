#!/bin/bash
# queue3.sh: replaces queue2 (stopped after OOM kills). One build at a time; waits for >=4 GB available and for
# no other agent's build_clip/matte_v2 run; retries a failed clip up to 2 more times.
gate() { while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 4096 ] || pgrep -f "video-pipeline/(build_clip|matte_v2|finalize_keyframed_loop).py" >/dev/null; do sleep 20; done; }
B=/workspace/lillith/scratch-dom/build_one.sh
for ct in predator_lean_in:c:121:force kneel_pout_beg:c:145 smug_smirk:a:121 tail_wrap_pull:b:121 kiss_then_come_here:a:121 \
          hug_screen_possessive:b:121 soul_contract_sign:a:145 seduce_blow_kiss_screen:a:121 seduce_tap_glass:a:121; do
  IFS=: read c t e f <<< "$ct"
  [ -z "$f" ] && [ -f /workspace/lillith/wt-dom-clips/assets/generated/$c/$c.mp4 ] && continue
  for try in 1 2 3; do gate; $B $c $t 1 $e && break; sleep 60; done
done
gate
sed -i 's/^while pgrep.*done$/true/' stalk.sh
bash /workspace/lillith/scratch-dom/stalk.sh
echo QUEUE3 DONE
