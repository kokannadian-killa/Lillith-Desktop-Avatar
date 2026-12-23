#!/bin/bash
set -o pipefail
L=/workspace/lillith; WT=/workspace/lillith-wt-apk-pieces; cd $WT || exit 1
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$L/target-b49 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only \
  RUSTFLAGS="-D warnings" RUSTUP_TOOLCHAIN=1.85
C="flock /tmp/lillith-cargo.lock cargo +1.85"
P=0; F=0; FAILS=""
dfg(){ a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 8 ] || { echo "STOP: disk ${a}G < 8G"; echo "PASS=$P FAIL=$F$FAILS"; exit 9; }; }
waitload(){ while [ $(awk "/MemAvailable/{print int(\$2/1048576)}" /proc/meminfo) -lt 3 ]; do echo "  waiting for RAM"; sleep 30; done; }
step(){ echo "=== $* ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"; dfg; waitload
  if "$@"; then P=$((P+1)); echo "PASS: $*"; else F=$((F+1)); FAILS="$FAILS | $*"; echo "FAIL: $*"; fi; }
echo "HEAD $(git rev-parse HEAD)"
echo "parents $(git log -1 --format='%P')"
# 1 import-manifest check
step $C run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
# 2 toml clip count
step bash -c 'n=$(grep -c "^\[clips\.[^.]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 265 ]'
# 3 json clip count
step bash -c 'n=$(python3 -c "import json; print(len(json.load(open(\"assets/generated/manifest.json\"))[\"animations\"]))"); echo "json_clips=$n"; [ "$n" -eq 265 ]'
# 4 drool + 7 lonely + 4 idle-tease-3 present
step bash -c 'rg -q "\[clips\.thirsty_pant_drool_lean\]" assets/generated/manifest.toml && rg -q "\"name\": \"thirsty_pant_drool_lean\"" assets/generated/manifest.json && echo "drool present"'
step bash -c 'for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "7 lonely present"'
step bash -c 'for c in idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "4 idle-tease-3 present"'
# 5 exactly 12 idle-tease-3 polish files vs origin/main
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 12 ]'
# 6 only those 4 clip paths
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "^assets/generated/(idle_tease_deep_breath_hold|idle_tease_collar_tug_smirk|idle_tease_knee_sway_lip_trace|idle_tease_heels_click_wink)/" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only intended 4 idle-tease-3 polish paths"'
# 7 no asset deletes/renames
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
# 8 no Rust / Cargo / perch_sit / manifests changes
step bash -c 'git diff --name-only origin/main...HEAD | grep -qiE "\.rs$|Cargo\.(toml|lock)|perch_sit|manifest\.(json|toml)|generated_set\.rs|make_manifest_v2\.py" && exit 1 || echo "no Rust/Cargo/perch_sit/manifest vs main"'
# 9 polished changed; bounce-1 / bounce-2 / lonely-polish / window / drool / perch identical
step bash -c '
for c in idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink; do
  git diff --quiet origin/main...HEAD -- assets/generated/$c && { echo "unchanged: $c"; exit 1; }
done
for c in \
  lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention \
  lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along \
  thirsty_pant_drool_lean \
  blow_kiss_hip_pop body_roll_slow body_roll_to_viewer dance hip_pop_beckon hip_pop_wink hip_sway hip_sway_slow idle_flirt_shy_giggle idle_yawn_stretch tiptoe_bounce \
  bend_forward_wink chest_press_tease cleavage_beckon kneel_sit_back_beckon lean_forward lean_tease predator_lean_in \
  squeeze_bent_over_cleavage squeeze_chest_push_shimmy squeeze_hands_press_tease squeeze_seated_lip_bite \
  tease_arms_crossed_lift tease_hipsway_chest_press \
  perch_sit blend_drag_held_to_perch_sit; do
  git diff --quiet origin/main -- assets/generated/$c || { echo "changed unexpectedly: $c"; exit 1; }
done
echo "4 idle-tease-3 polished; bounce-1/bounce-2/lonely/window/drool/perch identical to origin/main"
'
# 10 manifests identical to origin/main
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/manifest.json assets/generated/manifest.toml && echo "manifests untouched" || { echo "manifests changed unexpectedly"; exit 1; }'
# 11 identity of the 4 polished clips
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
want={
  "idle_tease_deep_breath_hold": (2, {"allure","baked_motion","cleavage_zoom","idle_tease","idle_variant","severity:2","variant_of:idle"}),
  "idle_tease_collar_tug_smirk": (3, {"allure","baked_motion","cleavage_zoom","idle_tease","idle_variant","severity:3","variant_of:idle"}),
  "idle_tease_knee_sway_lip_trace": (3, {"allure","baked_motion","cleavage_zoom","idle_tease","idle_variant","severity:3","variant_of:idle"}),
  "idle_tease_heels_click_wink": (3, {"allure","baked_motion","cleavage_zoom","idle_tease","idle_variant","severity:3","variant_of:idle"}),
}
bad=[]
for n,(sev,want_tags) in want.items():
    a=anims[n]
    tags=set(a.get("tags") or [])
    ok=(a.get("severity")==sev and float(a.get("fps") or 0)==12.0 and a.get("loop") is True
        and not a.get("system") and tags==want_tags)
    print(n, "sev", a.get("severity"), "fps", a.get("fps"), "loop", a.get("loop"),
          "system", a.get("system"), "tags", a.get("tags"), "OK" if ok else "BAD")
    if not ok: bad.append(n)
    j=json.load(open(f"assets/generated/{n}/{n}.json"))
    print("  frame_count", j.get("frame_count"), "fps", j.get("fps"))
    if j.get("frame_count") != 192 or float(j.get("fps") or 0) != 12.0:
        bad.append(n+":frames")
sys.exit(0 if not bad else 1)
PY
'
# 12 fmt
step $C fmt --all -- --check
# 13 clippy
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
# 14 build
step $C build --workspace --locked -j 2
# wait for disk before tests
for i in $(seq 1 180); do a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 10 ] && break; echo "  waiting for disk (${a}G) $(date +%T)"; sleep 60; done
# 15 test (re-run once on known flake if Rust unchanged)
TEST_OUT=$(mktemp)
set +e
echo "=== cargo test ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"
dfg; waitload
$C test --workspace --locked --no-fail-fast -j 2 2>&1 | tee "$TEST_OUT"
TEST_RC=${PIPESTATUS[0]}
set -e
if [ "$TEST_RC" -eq 0 ]; then
  P=$((P+1)); echo "PASS: cargo test"
else
  FLAKE="lillith-learn workers::build::tests::bwrap_work_dir_overshoot_stays_well_under_one_old_fsize"
  FAIL_COUNT=$(grep -c "^test .* FAILED$" "$TEST_OUT" || true)
  ONLY_FLAKE=0
  if [ "$FAIL_COUNT" -eq 1 ] && grep -q "$FLAKE" "$TEST_OUT" && git diff --quiet origin/main...HEAD -- '*.rs' 'Cargo.toml' 'Cargo.lock' '**/Cargo.toml' '**/Cargo.lock'; then
    ONLY_FLAKE=1
  fi
  if [ "$ONLY_FLAKE" -eq 1 ]; then
    echo "NOTE: known flake under -j2; Rust unchanged vs main; re-running full cargo test once"
    set +e
    $C test --workspace --locked --no-fail-fast -j 2 2>&1 | tee "$TEST_OUT"
    TEST_RC=${PIPESTATUS[0]}
    set -e
    if [ "$TEST_RC" -eq 0 ]; then
      P=$((P+1)); echo "PASS: cargo test (after flake re-run)"
    else
      F=$((F+1)); FAILS="$FAILS | cargo test (re-run still failed)"; echo "FAIL: cargo test re-run"
    fi
  else
    F=$((F+1)); FAILS="$FAILS | cargo test"; echo "FAIL: cargo test"
  fi
fi
rm -f "$TEST_OUT"
# 16 pytest
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
# 17 lfs fsck
step git lfs fsck
# 18 file count >= main (expect 938)
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only origin/main assets art | wc -l); echo "files $n vs main $m"; [ "$n" -ge "$m" ]'
# 19 no oversized
step bash -c 'big=$(find assets art -type f -size +1023M 2>/dev/null); [ -z "$big" ] || { echo "$big"; exit 1; }; echo "no oversized asset files"'
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
[ "$F" -eq 0 ]
