#!/bin/bash
source /workspace/lillith/perch_engine_work/env.sh
echo "start $(date +%T) df=$(df -h / --output=avail | tail -1)"
cargo +1.85 test -j 2 --locked -p lillith-overlay -p lillith-anim --lib 2>&1 | grep -E "^(error|warning)|-->|test result|FAILED|panicked|failures:|^    [a-z_:]+$" | head -80
echo "rc=${PIPESTATUS[0]} end $(date +%T)"
