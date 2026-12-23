#!/bin/bash
export WT=wt-batch70
C=/workspace/lillith/gate70/cargo.sh
$C g1-fmt fmt --all --check; echo "fmt $?"
$C g2-clippy clippy --locked -j 2 --workspace --all-targets -- -D warnings; echo "clippy $?"
$C g3-win check --locked -j 2 -p lillith --no-default-features --features windows --target x86_64-pc-windows-gnu; echo "win $?"
$C g4-test test --locked -j 2 --workspace --no-fail-fast; echo "test $?"
