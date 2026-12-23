#!/bin/bash
# usage: memref-gate.sh <cargo args...>  (waits until <=2 other top-level cargo jobs)
export PATH=~/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-memref CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only
cd /workspace/lillith/wt-memref
while :; do
  n=$(pgrep -f '^(\S*/)?cargo(\s|$)' | wc -l)
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9)
  if [ "$free" -lt 8 ]; then echo "DISK LOW ${free}G, stopping"; exit 99; fi
  [ "$n" -le 2 ] && break
  sleep 20
done
echo "== start $(date +%T): cargo +1.85 $*"
cargo +1.85 "$@"
rc=$?
echo "== rc=$rc $(date +%T)"
exit $rc
