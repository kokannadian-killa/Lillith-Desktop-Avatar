#!/bin/bash
# pause my jobs if disk < 8.5G
S=/workspace/lillith/scratch-outfit-xmas1
while true; do f=$(df --output=avail -BM / | tail -1 | tr -dc 0-9); if [ "$f" -lt 8250 ]; then touch $S/STOPQ; pkill -f "target-outfit-xmas1.*cargo|CARGO_TARGET_DIR=/workspace/lillith/target-outfit-xmas1"; pkill -f "cargo build -j 2 -p import-manifest --manifest-path /workspace/lillith/wt-outfit-xmas1"; echo "$(date +%H:%M) watchdisk: ${f}M -> STOPQ" >> $S/STATUS.txt; fi; sleep 20; done
