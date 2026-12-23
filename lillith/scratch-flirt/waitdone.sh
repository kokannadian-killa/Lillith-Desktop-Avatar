#!/bin/bash
# waitdone.sh: block until a new "<clip> done" line appears in queue.log, then print it
S=/workspace/lillith/scratch-flirt; n=$(grep -c ' done$' $S/queue.log)
while [ $(grep -c ' done$' $S/queue.log) -le $n ]; do sleep 20; done
echo "NEWDONE $(grep ' done$' $S/queue.log | tail -1)"
