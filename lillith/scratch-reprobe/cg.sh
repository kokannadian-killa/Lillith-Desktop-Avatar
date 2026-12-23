#!/bin/bash
# cargo gate wrapper: waits while >=2 cargo/rustc processes run box-wide, checks disk.
cd /workspace/lillith/wt-voice-reprobe
export CARGO_TARGET_DIR=/workspace/lillith/target-daemon CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-voice-reprobe=wt-voice-reprobe"
while :; do
  n=$(ps -eo comm= | grep -cE '^(cargo|rustc)$')
  [ "$n" -lt 2 ] && break
  echo "waiting: $n cargo/rustc running"; sleep 20
done
free=$(df -BG --output=avail /workspace | tail -1 | tr -dc 0-9)
echo "free=${free}G"
if [ "$free" -lt 4 ]; then echo "DISK LOW, abort"; exit 99; fi
sub=$1; shift
exec /home/box/.cargo/bin/cargo +1.85 "$sub" -j 2 "$@"
