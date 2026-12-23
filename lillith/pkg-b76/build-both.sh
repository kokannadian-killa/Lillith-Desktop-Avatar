#!/bin/bash
# linux release bins, then windows release exes; each under the cargo flock
cd /workspace/lillith/pkg-b76
bash ./build-linux.sh || exit $?
flock /tmp/lillith-cargo.lock bash ./build-win.sh
