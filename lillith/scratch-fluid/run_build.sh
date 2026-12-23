#!/bin/bash
set -e
export LILLITH_V2=/workspace/lillith/scratch-fluid/v2 LILLITH_MATTE_CACHE=/workspace/lillith/scratch-fluid/cache OMP_NUM_THREADS=2
WT=/workspace/lillith/wt-fluid-bounce; VP=$WT/tools/video-pipeline
mkdir -p $LILLITH_V2
for c in "$@"; do
  read FR SC CX FACE NOTE < <(python3 -c "import json;p=json.load(open('plan.json'))['$c'];print(','.join(map(str,p['frames'])),p['scale'],p['cx'],p['facing'].split()[0],'x')")
  echo "=== $c $(date +%T) build"
  python3 $VP/build_clip.py --clip $c --video $WT/assets/source/video/$c/${c}_v3_a.mp4 --start 1 --stop 2 --frames $FR --fps 12 --scale $SC --cx-src $CX --center fixed --mode loop --facing front --note "fluid-bounce 12 fps pilot: even-time resample of the same source span, same loop length"
  echo "=== $c $(date +%T) matte_v2"
  python3 $VP/matte_v2.py $c --threads 2
  echo "=== $c $(date +%T) done"
done
