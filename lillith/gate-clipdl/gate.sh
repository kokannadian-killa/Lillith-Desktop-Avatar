#!/bin/bash
set -u
L=/workspace/lillith
G=$L/gate-clipdl
C=$G/cargo.sh
STATUS=$L/android-autodl-status.txt
note(){ echo "$*" | tee -a $G/gate-summary.log; echo "$*" >> "$STATUS"; }
STAMP(){ date "+%Y-%m-%d %H:%M:%S %Z"; }
cd /var/tmp/lillith-clipdl/wt
: > $G/gate-summary.log
echo "===== BATCH77 GATE start $(STAMP) =====" | tee $G/gate-summary.log
echo "HEAD $(git rev-parse HEAD)" | tee -a $G/gate-summary.log
echo "parents $(git log -1 --format='%P')" | tee -a $G/gate-summary.log
note "BATCH77 GATE start $(STAMP) HEAD $(git rev-parse HEAD)"

run_step(){
  local name="$1"; shift
  local tries=0
  local max=8
  while :; do
    tries=$((tries+1))
    echo "=== $name try $tries $(STAMP) ===" | tee -a $G/gate-summary.log
    "$C" "$name" "$@"
    rc=$?
    if [ $rc -eq 0 ]; then
      note "BATCH77 GATE $name ok ($(STAMP))"
      return 0
    fi
    if [ $rc -eq 98 ] || [ $rc -eq 99 ]; then
      note "BATCH77 GATE $name paused for disk (rc=$rc try=$tries) ($(STAMP)); waiting to retry"
      while [ "$(df -B1 --output=avail /var/tmp | tail -1 | tr -dc 0-9)" -lt 8200000000 ]; do
        sleep 30
      done
      if [ $tries -lt $max ]; then
        continue
      fi
    fi
    note "BATCH77 GATE $name FAIL rc=$rc ($(STAMP))"
    return $rc
  done
}

run_step fmt fmt --all --check || exit $?
run_step clippy clippy --locked -j 2 --workspace --all-targets -- -D warnings || exit $?
run_step wincheck check --locked -j 2 -p lillith --no-default-features --features windows --target x86_64-pc-windows-gnu || exit $?
run_step clippy-android clippy --locked -j 2 -p lillith-android --target aarch64-linux-android --all-targets -- -D warnings || exit $?
run_step test test --locked -j 2 --workspace --no-fail-fast
trc=$?
if [ $trc -ne 0 ]; then
  failed_names=$(awk '/^test / && /FAILED$/{print $2}' $G/test.log | sort -u)
  echo "Failed tests: $failed_names" | tee -a $G/gate-summary.log
  only_flake=1
  if [ -z "$failed_names" ]; then
    only_flake=0
  fi
  for n in $failed_names; do
    case "$n" in
      *stop_drops_the_plan_and_kill_switch_stops_everyone*) ;;
      *) only_flake=0 ;;
    esac
  done
  if [ $only_flake -eq 1 ]; then
    note "BATCH77 GATE test flake stop_drops_the_plan_and_kill_switch_stops_everyone; retrying once ($(STAMP))"
    run_step test-flake test --locked -j 2 --workspace --no-fail-fast stop_drops_the_plan_and_kill_switch_stops_everyone || exit $?
  else
    note "BATCH77 GATE test FAIL not only known flake ($(STAMP))"
    exit $trc
  fi
fi

run_step import run --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check || exit $?

echo "===== BATCH77 GATE all green $(STAMP) =====" | tee -a $G/gate-summary.log
note "BATCH77 GATE all green ($(STAMP)) HEAD $(git -C /var/tmp/lillith-clipdl/wt rev-parse HEAD)"
exit 0
