#!/bin/bash
R=/workspace/lillith/memfix-logs/run.sh
cd /workspace/lillith/wt-memfix
echo "fmt: $(PATH=~/.cargo/bin:$PATH cargo +1.85 fmt --all --check >/dev/null 2>&1 && echo pass || echo FAIL)"
$R clippy clippy --workspace --all-targets --locked -j 2 -- -D warnings || exit 1
$R build build --workspace --locked -j 2 || exit 2
$R test test --workspace --locked -j 2 || exit 3
$R wincheck check --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows || exit 4
echo GATE_DONE
