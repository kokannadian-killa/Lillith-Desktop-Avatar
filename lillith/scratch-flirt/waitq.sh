#!/bin/bash
cd /workspace/lillith/scratch-flirt
while pgrep -f "[p]ipe\.sh summer" >/dev/null || ./summary.sh 2>/dev/null | grep -q PENDING; do sleep 60; done
echo DRAINED; ./summary.sh | grep summer
