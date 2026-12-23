#!/bin/bash
gate() { while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 4096 ] || pgrep -f "video-pipeline/(build_clip|matte_v2|finalize_keyframed_loop).py" >/dev/null; do sleep 15; done; }
B=/workspace/lillith/scratch-slutty/build_one.sh
run() { for try in 1 2; do gate; $B "$@" && return 0; sleep 30; done; return 1; }
run hip_sway_slow a 1 121
run dom_throne_lean a 1 121 --tag dom
run kneel_sit_back_beckon b 1 145
run taskbar_lounge_lie a 1 121 --scale 0.45
run come_hither_crawl b 1 145
echo QUEUE DONE
