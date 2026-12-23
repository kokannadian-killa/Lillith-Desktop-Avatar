#!/bin/bash
S=/workspace/lillith/scratch-reprobe
W=x86_64-pc-windows-gnu
run(){ n=$1; shift; $S/cg.sh "$@" > $S/$n.log 2>&1; echo "$n exit=$?" >> $S/gate.out; }
: > $S/gate.out
run clippy clippy --workspace --all-targets --locked -- -D warnings
run test test --workspace --locked
run w1 check --target $W --locked -p lillith --no-default-features --features windows
run w2 check --target $W --locked -p lillith-settings-gui
run w3 check --target $W --locked -p lillith-admin
run wc clippy --target $W --locked -p lillith-core --all-targets -- -D warnings
run wv clippy --target $W --locked -p lillith-voice --all-targets --all-features -- -D warnings
echo DONE >> $S/gate.out
