#!/bin/bash
gate() { while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 4096 ] || pgrep -f "video-pipeline/(build_clip|matte_v2|finalize_keyframed_loop).py" >/dev/null; do sleep 15; done; }
B=/workspace/lillith/scratch-19/build_one.sh
run() { for try in 1 2; do gate; $B "$@" && return 0; sleep 30; done; return 1; }
run hair_twirl_lip_bite a 1 121
run dom_chin_tilt_summon a 1 121 --tag dom
run tail_heart_wink a 1 121
run trace_heart_on_glass b 1 121
run leg_cross_slow_sit a 1 121
echo QUEUE DONE
