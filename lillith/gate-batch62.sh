#!/bin/bash
set -o pipefail
# Gate for ci/batch62 = polish/chest-bounce-3 (dropout fill + mfix/edge2 on 8 bounce-3 clips)
# Adapted from gate-batch61.sh; adds frame_count identity checks to prevent silent retime.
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
# 5 exactly 24 bounce-3 files vs origin/main
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 24 ]'
# 6 only those 8 clip paths
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "^assets/generated/(idle_a|idle_b|idle_flirt_hip_lean|idle_flirt_lip_bite|idle_flirt_look_away|hair_twirl_lip_bite|lean_doorframe_smolder|idle_flirt_pigtail_twirl)/" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only intended 8 bounce-3 paths"'
# 7 no asset deletes/renames
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
# 8 no Rust / Cargo / perch_sit / manifests changes
step bash -c 'git diff --name-only origin/main...HEAD | grep -qiE "\.rs$|Cargo\.(toml|lock)|perch_sit|manifest\.(json|toml)|generated_set\.rs|make_manifest_v2\.py" && exit 1 || echo "no Rust/Cargo/perch_sit/manifest vs main"'
# 9 bounce-3 changed; bounce-1 polish / bounce-2 / idle-tease-3 polish / lonely / window / drool / skipped / left-alone / perch identical
step bash -c '
for c in idle_a idle_b idle_flirt_hip_lean idle_flirt_lip_bite idle_flirt_look_away hair_twirl_lip_bite lean_doorframe_smolder idle_flirt_pigtail_twirl; do
  git diff --quiet origin/main...HEAD -- assets/generated/$c && { echo "unchanged: $c"; exit 1; }
done
for c in \
  blow_kiss_hip_pop body_roll_slow body_roll_to_viewer dance hip_pop_beckon hip_pop_wink hip_sway hip_sway_slow idle_flirt_shy_giggle idle_yawn_stretch tiptoe_bounce \
  bend_forward_wink chest_press_tease cleavage_beckon kneel_sit_back_beckon lean_forward lean_tease predator_lean_in \
  squeeze_bent_over_cleavage squeeze_chest_push_shimmy squeeze_hands_press_tease squeeze_seated_lip_bite \
  tease_arms_crossed_lift tease_hipsway_chest_press \
  idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink \
  lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention \
  lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along \
  thirsty_pant_drool_lean \
  idle_flirt_glove_adjust idle_flirt_tail_curl \
  idle_flirt_foot_tap idle_flirt_hands_behind_sway idle_flirt_stretch \
  perch_sit blend_drag_held_to_perch_sit; do
  git diff --quiet origin/main -- assets/generated/$c || { echo "changed unexpectedly: $c"; exit 1; }
done
echo "8 bounce-3 changed; polish/bounce-2/idle-tease/lonely/window/drool/skipped/left-alone/perch identical to origin/main"
'
# 10 manifests identical to origin/main
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/manifest.json assets/generated/manifest.toml && echo "manifests untouched" || { echo "manifests changed unexpectedly"; exit 1; }'
# 11 idle still aliases idle_a
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys,re
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
idle=anims["idle"]
sheet=idle.get("sheet") or ""
video=idle.get("video") or ""
toml=open("assets/generated/manifest.toml").read()
m_t=re.search(r"\[clips\.idle\](.*?)(?=\n\[|\Z)", toml, re.S)
block=m_t.group(1) if m_t else ""
ok_sheet = "idle_a/idle_a_sheet.png" in (sheet + block)
ok_video = "idle_a/idle_a.mp4" in (video + block)
print("idle sheet", sheet, "video", video, "alias_of", idle.get("alias_of"))
print("toml refs idle_a:", "idle_a" in block)
tags=set(idle.get("tags") or [])
print("idle tags has baked_motion:", "baked_motion" in tags)
print("OK" if ok_sheet and ok_video else "BAD")
sys.exit(0 if ok_sheet and ok_video else 1)
PY
'
# 12 chest_bounce_bake + native fps/frame_count/loop; idle_flirt_look_away included; baked_motion on all 8 + idle
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
clips=["idle_a","idle_b","idle_flirt_hip_lean","idle_flirt_lip_bite","idle_flirt_look_away","hair_twirl_lip_bite","lean_doorframe_smolder","idle_flirt_pigtail_twirl"]
fps_expect={"idle_a":11.0,"idle_b":9.0}
frame_expect={"idle_a":72,"idle_b":36,"idle_flirt_hip_lean":47,"idle_flirt_lip_bite":47,"idle_flirt_look_away":47,"hair_twirl_lip_bite":60,"lean_doorframe_smolder":60,"idle_flirt_pigtail_twirl":59}
bad=[]
if "idle_flirt_look_away" not in clips:
    bad.append("look_away_missing_from_list")
for n in clips:
    a=anims[n]
    tags=set(a.get("tags") or [])
    if "baked_motion" not in tags:
        print(n, "MISSING baked_motion"); bad.append(n+":baked")
    j=json.load(open(f"assets/generated/{n}/{n}.json"))
    has_bake="chest_bounce_bake" in j
    fps=float(j.get("fps") or 0)
    mfps=float(a.get("fps") or 0)
    loop=a.get("loop")
    exp_fps=fps_expect.get(n, 12.0)
    exp_fc=frame_expect[n]
    jfc=int(j.get("frame_count") or 0)
    mfc=int(a.get("frame_count") or 0)
    ok_fps = abs(mfps - exp_fps) < 0.01 and abs(fps - exp_fps) < 0.01
    ok_fc = (jfc == exp_fc) and (mfc == exp_fc)
    ok_loop = (loop is True) and (j.get("loop") is True)
    print(n, "bake", has_bake, "json_fps", j.get("fps"), "m_fps", a.get("fps"), "json_fc", jfc, "m_fc", mfc, "loop", loop, "OK" if has_bake and ok_fps and ok_fc and ok_loop else "BAD")
    if not has_bake: bad.append(n+":bake")
    if not ok_fps: bad.append(n+":fps")
    if not ok_fc: bad.append(n+":frame_count")
    if not ok_loop: bad.append(n+":loop")
idle=anims["idle"]
if "baked_motion" not in set(idle.get("tags") or []):
    print("idle MISSING baked_motion"); bad.append("idle:baked")
else:
    print("idle baked_motion OK")
# confirm look_away is among changed files
import subprocess
changed=subprocess.check_output(["git","diff","--name-only","origin/main...HEAD"], text=True)
if "idle_flirt_look_away/" not in changed:
    print("idle_flirt_look_away NOT in diff"); bad.append("look_away:not_changed")
else:
    print("idle_flirt_look_away included in changed clips")
sys.exit(0 if not bad else 1)
PY
'
# 13 fmt
step $C fmt --all -- --check
# 14 clippy
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
# 15 build
step $C build --workspace --locked -j 2
# wait for disk before tests
for i in $(seq 1 180); do a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 10 ] && break; echo "  waiting for disk (${a}G) $(date +%T)"; sleep 60; done
# 16 test (re-run once on known flake if Rust unchanged)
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
# 17 pytest
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
# 18 lfs fsck
step git lfs fsck
# 19 file count >= main (expect 938)
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only origin/main assets art | wc -l); echo "files $n vs main $m"; [ "$n" -ge "$m" ]'
# 20 no oversized
step bash -c 'big=$(find assets art -type f -size +1023M 2>/dev/null); [ -z "$big" ] || { echo "$big"; exit 1; }; echo "no oversized asset files"'
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
[ "$F" -eq 0 ]
