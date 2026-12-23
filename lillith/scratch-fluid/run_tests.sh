#!/bin/bash
cd /workspace/lillith/wt-fluid-bounce
while true; do
  n=$(pgrep -x cargo | wc -l); n2=$(pgrep -f "cargo-clippy|cargo check|cargo test|cargo build" | wc -l)
  free=$(df --output=avail -BG /workspace | tail -1 | tr -dc 0-9)
  if [ "$(pgrep -f 'cargo (check|build|test|clippy)|cargo-clippy' | xargs -r -n1 ps -o ppid= -p | sort -u | wc -l)" -lt 2 ] && [ "$free" -ge 8 ]; then break; fi
  sleep 20
done
echo "start $(date +%T) free ${free}G"
export CARGO_TARGET_DIR=/workspace/lillith/target-fluid CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
flock /tmp/lillith-video.lock cargo test -j 2 -p lillith-core -p lillith-anim
echo "rc $? $(date +%T)"
rm -rf /workspace/lillith/target-fluid
