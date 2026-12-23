#!/bin/bash
# holdlock.sh TAG : hold /tmp/lillith-video.lock until $S/lock_TAG is removed (max 20 min)
S=/workspace/lillith/scratch-outfit-xmas1; touch $S/lock_$1
flock /tmp/lillith-video.lock bash -c "touch $S/locked_$1; for i in \$(seq 1200); do [ -e $S/lock_$1 ] || break; sleep 1; done; rm -f $S/locked_$1"
