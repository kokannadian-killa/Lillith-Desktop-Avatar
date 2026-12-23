#!/bin/bash
# hold the shared video lock while the already-running foot_tap matte_v2 finishes, then do sway_dance under the lock
cd /workspace/lillith/scratch-fluid
flock /tmp/lillith-video.lock sh -c 'while kill -0 3579004 2>/dev/null; do sleep 5; done'
echo "=== idle_flirt_foot_tap $(date +%T) done"
export LILLITH_V2=/workspace/lillith/scratch-fluid/v2 LILLITH_MATTE_CACHE=/workspace/lillith/scratch-fluid/cache OMP_NUM_THREADS=2
WT=/workspace/lillith/wt-fluid-bounce; VP=$WT/tools/video-pipeline; c=sway_dance
read FR SC CX < <(python3 -c "import json;p=json.load(open('plan.json'))['$c'];print(','.join(map(str,p['frames'])),p['scale'],p['cx'])")
echo "=== $c $(date +%T) build"
flock /tmp/lillith-video.lock python3 $VP/build_clip.py --clip $c --video $WT/assets/source/video/$c/${c}_v3_a.mp4 --start 1 --stop 2 --frames $FR --fps 12 --scale $SC --cx-src $CX --center fixed --mode loop --facing front --note "fluid-bounce 12 fps pilot: even-time resample of the same source span, same loop length" || exit 1
echo "=== $c $(date +%T) matte_v2"
flock /tmp/lillith-video.lock python3 $VP/matte_v2.py $c --threads 2 || exit 1
echo "=== $c $(date +%T) done"
