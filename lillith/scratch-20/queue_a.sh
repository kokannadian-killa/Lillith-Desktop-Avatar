#!/bin/bash
gate() { while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 4096 ] || pgrep -f "video-pipeline/(build_clip|matte_v2|finalize_keyframed_loop).py" >/dev/null; do sleep 15; done; }
B=/workspace/lillith/scratch-20/build_one.sh
run() { for try in 1 2; do gate; $B "$@" && return 0; sleep 30; done; return 1; }
for job in "$@"; do run $job; done
echo QUEUE DONE
