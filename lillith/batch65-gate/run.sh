#!/bin/bash
# Independent gate for ci/batch65 (3eba44ec). Do not push. Do not delete others' caches.
set -uo pipefail
WT=/workspace/lillith/wt-ci-batch65
OUT=/workspace/lillith/batch65-gate
TARGET=/workspace/lillith/target-swarm-xstop
FLOOR=$((8 * 1024 * 1024 * 1024))
export CARGO_TARGET_DIR="$TARGET"
export RUSTFLAGS='-D warnings'
export CARGO_TERM_COLOR=never
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$WT" || exit 1

log() { echo "$*" | tee -a "$OUT/summary.txt"; }

avail_bytes() { df -B1 --output=avail /workspace | tail -1 | tr -dc 0-9; }
avail_h() { df -h /workspace | tail -1; }

check_disk() {
  local step="$1"
  local a
  a=$(avail_bytes)
  local h
  h=$(avail_h)
  log "DISK before ${step}: ${h}  bytes=${a}"
  if [ -z "$a" ] || [ "$a" -lt "$FLOOR" ]; then
    log "ABORT: free space is below the 8G floor before ${step}. Not starting cargo. Not deleting anyone else's caches or worktrees."
    echo "abort:${step}" >> "$OUT/rc.txt"
    return 1
  fi
  return 0
}

snapshot_xdg() {
  local tag="$1"
  local RUNTIME="${XDG_RUNTIME_DIR:-/tmp/xdg-runtime-box-16}"
  {
    echo "time=$(date -R)"
    echo "tag=${tag}"
    echo "XDG_RUNTIME_DIR=$RUNTIME"
    echo "XDG_STATE_HOME=${XDG_STATE_HOME:-}"
    find "$RUNTIME" -ls 2>/dev/null
    echo "--- lillith/stop ---"
    if [ -e "$RUNTIME/lillith/stop" ]; then
      echo "PRESENT"
      find "$RUNTIME/lillith" -ls
    else
      echo "ABSENT $RUNTIME/lillith/stop"
    fi
    find /tmp /run/user -path '*/lillith/stop*' 2>/dev/null || true
  } > "$OUT/xdg-${tag}.txt"
}

run_cargo() {
  local name="$1"
  shift
  check_disk "$name" || return 2
  log "START ${name} $(date +%T) :: cargo $*"
  # already holding flock as this whole script is under flock
  cargo "$@" > "$OUT/${name}.log" 2>&1
  local rc=$?
  log "END ${name} rc=${rc} $(date +%T)  $(avail_h)"
  echo "${name} rc=${rc}" >> "$OUT/rc.txt"
  # extract test result lines if any
  rg -n '^test result:|^error:|FAILED|could not compile|error\[E' "$OUT/${name}.log" | tee -a "$OUT/summary.txt" >/dev/null || true
  tail -20 "$OUT/${name}.log" | sed 's/^/  | /' | tee -a "$OUT/summary.txt"
  return $rc
}

: > "$OUT/summary.txt"
: > "$OUT/rc.txt"
log "GATE start $(date -R)"
log "HEAD=$(git rev-parse HEAD) branch=$(git branch --show-current)"
log "CARGO_TARGET_DIR=$CARGO_TARGET_DIR RUSTFLAGS=$RUSTFLAGS rustc=$(rustc --version)"
log "$(avail_h)"
snapshot_xdg before-cargo

FAILED=0

run_cargo clippy-core clippy -p lillith-core --all-targets -j 2 -- -D warnings || FAILED=1
run_cargo clippy-settings clippy -p lillith-settings-gui --all-targets -j 2 -- -D warnings || FAILED=1
run_cargo test-core test -p lillith-core --all-targets -j 2 || FAILED=1
run_cargo test-settings test -p lillith-settings-gui --all-targets -j 2 || FAILED=1
run_cargo test-lillith-ndf test -p lillith --no-default-features --all-targets -j 2 || FAILED=1
run_cargo test-setup test -p lillith-setup --all-targets -j 2 || FAILED=1
run_cargo test-workspace test --workspace -j 2 || FAILED=1

# Per-test exact runs for cross_process_stop
TESTS=$(cargo test -p lillith-core --test cross_process_stop -- --list 2>/dev/null | sed -n 's/: test$//p')
if [ -z "$TESTS" ]; then
  # list may have gone to stderr if compile; try log or known names
  TESTS="qa_xstop_role_entry
p0_settings_stop_all_from_separate_process_stops_worker_tree
control_in_process_stop_all_kills_worker_tree
red_hush_only_hushes_worker_tree_keeps_running
gap_in_process_stop_all_kills_setsid_escaped_descendant"
fi
log "EXACT tests: $(echo $TESTS | tr '\n' ' ')"
for t in $TESTS; do
  run_cargo "exact-${t}" test -p lillith-core --test cross_process_stop -j 2 -- --exact "$t" --test-threads=1 --nocapture || FAILED=1
done

snapshot_xdg after-cargo
log "GATE end $(date -R) FAILED=${FAILED}"
log "final $(avail_h)"
exit "$FAILED"
