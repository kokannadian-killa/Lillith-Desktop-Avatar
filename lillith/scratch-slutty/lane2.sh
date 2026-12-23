#!/bin/bash
gate() { while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 4096 ]; do sleep 15; done; }
export LANE2=1
B=/workspace/lillith/scratch-slutty/build_one.sh
run() { for try in 1 2; do gate; $B "$@" && return 0; sleep 30; done; return 1; }
run come_hither_crawl b 1 145
run kneel_sit_back_beckon b 1 145
echo LANE2 DONE
