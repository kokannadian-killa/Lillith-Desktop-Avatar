#!/bin/bash
G=/tmp/xstop-gate; rm -rf $G; mkdir -p $G; T=/workspace/lillith/xstop-test.sh
cd /workspace/lillith/wt-swarm-xstop; echo "HEAD $(git rev-parse --short HEAD)"
run(){ n=$1; shift; $T "$@" > $G/$n.log 2>&1; rc=$?; echo "$n exit=$rc $(grep -E '^test result' $G/$n.log | awk '{p+=$4; f+=$6; i+=$8} END {print "passed="p" failed="f" ignored="i}') $(grep -m1 ABORT $G/$n.log)"; }
run 01-clippy-core clippy -p lillith-core --lib --bins --examples --benches --test command_capture --test cross_process_stop --test physics_gait --test xstop_barrier_e2e -j 2 -- -D warnings
run 02-clippy-settings clippy -p lillith-settings-gui --all-targets -j 2 -- -D warnings
run 03-clippy-allTargets-core clippy -p lillith-core -p lillith-settings-gui --all-targets -j 2 -- -D warnings
run 04-core test -p lillith-core -j 2
run 05-qa-all test -p lillith-core --test cross_process_stop -j 2 -- --test-threads=1
for t in $(grep -A1 '^#\[test\]' crates/lillith-core/tests/cross_process_stop.rs | grep -oE '^fn [a-z0-9_]+' | awk '{print $2}'); do run 06-qa-exact-$t test -p lillith-core --test cross_process_stop -j 2 -- --exact $t --test-threads=1; done
run 07-xstop-e2e test -p lillith-core --test xstop_barrier_e2e -j 2 -- --nocapture
run 08-adv test -p lillith-core --test xstop_adversarial --locked -j 2 -- --nocapture --test-threads=1 --include-ignored
run 09-settings test -p lillith-settings-gui -j 2
run 10-lillith test -p lillith --no-default-features -j 2
echo GATE-DONE; df -h / | tail -1
