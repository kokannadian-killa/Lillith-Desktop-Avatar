#!/bin/bash
# usage: xstop-cargo.sh <cargo args...>  (runs in wt-swarm-xstop under the shared flock)
set -o pipefail
cd /workspace/lillith/wt-swarm-xstop
source /workspace/lillith/xstop-env.sh
export PATH=$HOME/.cargo/bin:$PATH
avail=$(df -BG --output=avail / | tail -1 | tr -dc 0-9)
echo "df avail before: ${avail}G"
if [ "$avail" -lt 8 ]; then echo "ABORT: under 8G free"; exit 99; fi
exec flock /tmp/lillith-cargo.lock bash -c 'avail=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); echo "df avail at lock: ${avail}G"; [ "$avail" -lt 8 ] && { echo "ABORT: under 8G free"; exit 99; }; exec cargo +1.85 "$@"' _ "$@"
