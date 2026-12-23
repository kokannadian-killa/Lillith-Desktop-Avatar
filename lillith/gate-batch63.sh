#!/bin/bash
set -o pipefail
# Gate for ci/batch63 = polish/chest-bounce-2 (pocket clear + dropout fill + mfix on 13 bounce-2 clips)
# Adapted from gate-batch62.sh; 39 files / 13 clips; lean_tease 9.92/loop false; 2 hole-fix without bake.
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
# 5 exactly 39 bounce-2 polish files vs origin/main
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 39 ]'
# 6 only those 13 clip paths
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "^assets/generated/(cleavage_beckon|chest_press_tease|lean_tease|lean_forward|predator_lean_in|kneel_sit_back_beckon|bend_forward_wink|tease_arms_crossed_lift|tease_hipsway_chest_press|squeeze_hands_press_tease|squeeze_seated_lip_bite|squeeze_bent_over_cleavage|squeeze_chest_push_shimmy)/" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only intended 13 bounce-2 paths"'
# 7 no asset deletes/renames
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
# 8 no Rust / Cargo / perch_sit / manifests changes
step bash -c 'git diff --name-only origin/main...HEAD | grep -qiE "\.rs$|Cargo\.(toml|lock)|perch_sit|manifest\.(json|toml)|generated_set\.rs|make_manifest_v2\.py" && exit 1 || echo "no Rust/Cargo/perch_sit/manifest vs main"'
# 9 bounce-2 changed; bounce-1 / bounce-3 / idle-tease-3 / lonely / drool / perch / left-alones identical
step bash -c '
for c in cleavage_beckon chest_press_tease lean_tease lean_forward predator_lean_in kneel_sit_back_beckon bend_forward_wink tease_arms_crossed_lift tease_hipsway_chest_press squeeze_hands_press_tease squeeze_seated_lip_bite squeeze_bent_over_cleavage squeeze_chest_push_shimmy; do
  git diff --quiet origin/main...HEAD -- assets/generated/$c && { echo "unchanged: $c"; exit 1; }
done
for c in \
  blow_kiss_hip_pop body_roll_slow body_roll_to_viewer dance hip_pop_beckon hip_pop_wink hip_sway hip_sway_slow idle_flirt_shy_giggle idle_yawn_stretch tiptoe_bounce \
  idle_a idle_b idle_flirt_hip_lean idle_flirt_lip_bite idle_flirt_look_away hair_twirl_lip_bite lean_doorframe_smolder idle_flirt_pigtail_twirl \
  idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink \
  lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention \
  lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along \
  thirsty_pant_drool_lean \
  perch_sit blend_drag_held_to_perch_sit \
  squeeze_lean_forward_arms come_hither_crawl kneel_hands_on_thighs tease_shoulder_glance_arch squeeze_kneel_press_wink; do
  git diff --quiet origin/main -- assets/generated/$c || { echo "changed unexpectedly: $c"; exit 1; }
done
echo "13 bounce-2 changed; bounce-1/bounce-3/idle-tease/lonely/drool/perch/left-alones identical to origin/main"
'
# 10 manifests identical to origin/main
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/manifest.json assets/generated/manifest.toml && echo "manifests untouched" || { echo "manifests changed unexpectedly"; exit 1; }'
# 11 finger_wag_tease still aliases lean_tease
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys,re
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
fw=anims["finger_wag_tease"]
sheet=fw.get("sheet") or ""
video=fw.get("video") or ""
toml=open("assets/generated/manifest.toml").read()
m_t=re.search(r"\[clips\.finger_wag_tease\](.*?)(?=\n\[|\Z)", toml, re.S)
block=m_t.group(1) if m_t else ""
ok_sheet = "lean_tease/lean_tease_sheet.png" in (sheet + block)
ok_video = "lean_tease/lean_tease.mp4" in (video + block)
ok_alias = fw.get("alias_of") == "lean_tease"
print("finger_wag_tease sheet", sheet, "video", video, "alias_of", fw.get("alias_of"))
print("toml refs lean_tease:", "lean_tease" in block)
tags=set(fw.get("tags") or [])
print("finger_wag_tease tags has baked_motion:", "baked_motion" in tags)
print("OK" if ok_sheet and ok_video and ok_alias else "BAD")
sys.exit(0 if ok_sheet and ok_video and ok_alias else 1)
PY
'
# 12 identity: fps/frame_count/loop/bake; hole-fix without bake; baked_motion on all 13 + finger_wag_tease
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys,subprocess
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
# name -> (fps, frame_count, loop, expect_chest_bounce_bake)
expect={
  "cleavage_beckon": (12.0, 84, True, True),
  "chest_press_tease": (12.0, 84, True, True),
  "lean_tease": (9.92, 24, False, True),
  "lean_forward": (12.0, 23, True, True),
  "predator_lean_in": (12.0, 60, True, True),
  "kneel_sit_back_beckon": (12.0, 72, True, True),
  "bend_forward_wink": (12.0, 36, True, True),
  "tease_arms_crossed_lift": (12.0, 204, True, True),
  "tease_hipsway_chest_press": (12.0, 180, True, True),
  "squeeze_hands_press_tease": (12.0, 204, True, True),
  "squeeze_seated_lip_bite": (12.0, 204, True, True),
  "squeeze_bent_over_cleavage": (12.0, 204, True, False),
  "squeeze_chest_push_shimmy": (12.0, 180, True, False),
}
hole_fix={"squeeze_bent_over_cleavage","squeeze_chest_push_shimmy"}
bad=[]
for n,(exp_fps,exp_fc,exp_loop,exp_bake) in expect.items():
    a=anims[n]
    tags=set(a.get("tags") or [])
    if "baked_motion" not in tags:
        print(n, "MISSING baked_motion"); bad.append(n+":baked")
    j=json.load(open(f"assets/generated/{n}/{n}.json"))
    has_bake="chest_bounce_bake" in j
    has_holes="tease_holes_fix" in j
    fps=float(j.get("fps") or 0)
    mfps=float(a.get("fps") or 0)
    loop=a.get("loop")
    jloop=j.get("loop")
    jfc=int(j.get("frame_count") or 0)
    mfc=int(a.get("frame_count") or 0)
    ok_fps = abs(mfps - exp_fps) < 0.01 and abs(fps - exp_fps) < 0.01
    ok_fc = (jfc == exp_fc) and (mfc == exp_fc)
    ok_loop = (loop is exp_loop) and (jloop is exp_loop)
    ok_bake = (has_bake is exp_bake)
    ok_holes = True
    if n in hole_fix:
        ok_holes = has_holes
        if not has_holes:
            bad.append(n+":tease_holes_fix")
    status = "OK" if has_bake==exp_bake and ok_fps and ok_fc and ok_loop and ok_holes else "BAD"
    print(n, "bake", has_bake, "holes", has_holes, "json_fps", j.get("fps"), "m_fps", a.get("fps"),
          "json_fc", jfc, "m_fc", mfc, "loop", loop, jloop, status)
    if not ok_bake: bad.append(n+":bake")
    if not ok_fps: bad.append(n+":fps")
    if not ok_fc: bad.append(n+":frame_count")
    if not ok_loop: bad.append(n+":loop")
fw=anims["finger_wag_tease"]
if "baked_motion" not in set(fw.get("tags") or []):
    print("finger_wag_tease MISSING baked_motion"); bad.append("finger_wag_tease:baked")
else:
    print("finger_wag_tease baked_motion OK")
changed=subprocess.check_output(["git","diff","--name-only","origin/main...HEAD"], text=True)
for n in expect:
    if f"{n}/" not in changed:
        print(n, "NOT in diff"); bad.append(n+":not_changed")
print("changed_clip_dirs_ok")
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
