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
step $C run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
step bash -c 'n=$(grep -c "^\[clips\.[^.]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 265 ]'
step bash -c 'n=$(python3 -c "import json; print(len(json.load(open(\"assets/generated/manifest.json\"))[\"animations\"]))"); echo "json_clips=$n"; [ "$n" -eq 265 ]'
step bash -c 'rg -q "\[clips\.thirsty_pant_drool_lean\]" assets/generated/manifest.toml && rg -q "\"name\": \"thirsty_pant_drool_lean\"" assets/generated/manifest.json && echo "drool present"'
step bash -c 'for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "7 lonely present"'
step bash -c 'for c in idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "4 idle_tease present"'
step bash -c 'python3 - <<"PY"
import json, subprocess
main=json.loads(subprocess.check_output(["git","show","origin/main:assets/generated/manifest.json"]))
cur=json.load(open("assets/generated/manifest.json"))
ms={a["name"] for a in main["animations"]}; cs={a["name"] for a in cur["animations"]}
miss=sorted(ms-cs)
print("missing_vs_main", miss)
print("new_on_tip", sorted(cs-ms))
raise SystemExit(1 if miss else 0)
PY'
step bash -c 'git diff --quiet origin/main -- assets/generated/perch_sit assets/generated/blend_drag_held_to_perch_sit && echo "perch_sit/blend untouched"'
step bash -c 'for c in idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink; do rg -q "$c" tools/video-pipeline/make_manifest_v2.py || exit 1; done; for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along; do rg -q "$c" tools/video-pipeline/make_manifest_v2.py && rg -q "$c" crates/lillith-anim/tests/generated_set.rs || exit 1; done; echo "VARIANT_OF idle4+lonely7 and generated_set lonely7 OK"'
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
step bash -c 'git diff --quiet origin/main -- assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean.json assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean.mp4 assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean_sheet.png && echo "drool assets identical to polished main"'
step $C fmt --all -- --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C build --workspace --locked -j 2
for i in $(seq 1 180); do a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 10 ] && break; echo "  waiting for disk (${a}G) $(date +%T)"; sleep 60; done
step $C test --workspace --locked --no-fail-fast -j 2
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
step git lfs fsck
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only origin/main assets art | wc -l); echo "files $n vs main $m"; [ "$n" -ge "$m" ]'
step bash -c 'big=$(find assets art -type f -size +1023M 2>/dev/null); [ -z "$big" ] || { echo "$big"; exit 1; }; echo "no oversized asset files"'
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
[ "$F" -eq 0 ]
