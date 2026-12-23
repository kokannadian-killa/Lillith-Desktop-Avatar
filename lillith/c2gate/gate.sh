#!/bin/bash
cd /workspace/lillith/wt-console2
source /workspace/lillith/c2gate/env.sh
L=/workspace/lillith/c2gate
run(){ n=$1; shift; "$@" > $L/step$n.log 2>&1; r=$?; echo "STEP $n EXIT $r" >> $L/gate.log; [ $r -eq 0 ] || exit $r; }
: > $L/gate.log
run 1 cargo +1.85 fmt --all --check
run 2 cargo +1.85 clippy --workspace --all-targets --locked -j 2 -- -D warnings
run 3 cargo +1.85 build --workspace --locked -j 2
run 4 cargo +1.85 test --workspace --locked -j 2
run 5 cargo +1.85 check --locked --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows -j 2
echo GATE GREEN >> $L/gate.log
