#!/bin/bash
set -euo pipefail
ROOT=/workspace/lillith
TOOLS=$ROOT/wt-sev5/tools/video-pipeline
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
export LILLITH_ASSETS=$ROOT/assets
LOG=$ROOT/sev5_work/logs/build_all.log
mkdir -p $ROOT/sev5_work/logs
exec > >(tee -a "$LOG") 2>&1
echo "=== build_all start $(date) free=$(df -h / | awk 'NR==2{print $4}') ==="
echo "Waiting for /tmp/lillith-video.lock ..."
flock /tmp/lillith-video.lock "$ROOT/sev5_work/build_all_locked.sh"
echo "=== build_all end $(date) ==="
