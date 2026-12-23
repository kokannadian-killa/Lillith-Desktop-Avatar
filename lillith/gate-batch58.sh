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
# 5 exactly 39 files vs origin/main
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 39 ]'
# 6 only those 13 clip paths
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "^assets/generated/(bend_forward_wink|chest_press_tease|cleavage_beckon|kneel_sit_back_beckon|lean_forward|lean_tease|predator_lean_in|squeeze_bent_over_cleavage|squeeze_chest_push_shimmy|squeeze_hands_press_tease|squeeze_seated_lip_bite|tease_arms_crossed_lift|tease_hipsway_chest_press)/" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only intended 13 clip paths"'
# 7 no asset deletes/renames
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
# 8 no Rust / Cargo / perch_sit / manifests changes
step bash -c 'git diff --name-only origin/main...HEAD | grep -qiE "\.rs$|Cargo\.(toml|lock)|perch_sit|manifest\.(json|toml)|generated_set\.rs|make_manifest_v2\.py" && exit 1 || echo "no Rust/Cargo/perch_sit/manifest vs main"'
# 9 bounced+holefix changed; protect sets identical
step bash -c '
for c in bend_forward_wink chest_press_tease cleavage_beckon kneel_sit_back_beckon lean_forward lean_tease predator_lean_in squeeze_bent_over_cleavage squeeze_chest_push_shimmy squeeze_hands_press_tease squeeze_seated_lip_bite tease_arms_crossed_lift tease_hipsway_chest_press; do
  git diff --quiet origin/main...HEAD -- assets/generated/$c && { echo "unchanged: $c"; exit 1; }
done
for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along thirsty_pant_drool_lean blow_kiss_hip_pop body_roll_slow body_roll_to_viewer dance hip_pop_beckon hip_pop_wink hip_sway hip_sway_slow idle_flirt_shy_giggle idle_yawn_stretch tiptoe_bounce idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink perch_sit blend_drag_held_to_perch_sit come_hither_crawl kneel_hands_on_thighs tease_shoulder_glance_arch squeeze_kneel_press_wink squeeze_lean_forward_arms; do
  git diff --quiet origin/main -- assets/generated/$c || { echo "changed unexpectedly: $c"; exit 1; }
done
echo "13 bounce2 clips changed; protect sets identical to origin/main"
'
# 10 manifests identical to origin/main
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/manifest.json assets/generated/manifest.toml && echo "manifests untouched" || { echo "manifests changed unexpectedly"; exit 1; }'
# 11 finger_wag_tease still aliases lean_tease
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys,re
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
fw=anims.get("finger_wag_tease")
lt=anims.get("lean_tease")
if not fw or not lt:
    print("missing finger_wag_tease or lean_tease"); sys.exit(1)
sheet=fw.get("sheet") or fw.get("sprite_sheet") or ""
video=fw.get("video") or fw.get("mp4") or ""
# also check toml
toml=open("assets/generated/manifest.toml").read()
# find finger_wag_tease block
mobj=re.search(r"\[clips\.finger_wag_tease\](.*?)(?=\n\[clips\.|\Z)", toml, re.S)
block=mobj.group(1) if mobj else ""
print("finger_wag_tease json keys sample:", {k:fw.get(k) for k in ("sheet","video","sprite_sheet","mp4","path","tags") if k in fw or True})
print("lean_tease sheet/video:", {k:lt.get(k) for k in ("sheet","video","sprite_sheet","mp4") if k in lt})
# Prefer paths that mention lean_tease
ok=False
# inspect common fields
for a in (fw,):
    for k,v in a.items():
        if isinstance(v,str) and "lean_tease" in v:
            print("json field", k, "=", v); ok=True
if "lean_tease" in block:
    print("toml block references lean_tease"); ok=True
    for line in block.strip().splitlines()[:20]:
        print(" ", line)
# Also check tags for baked_motion on both
for n in ("finger_wag_tease","lean_tease"):
    tags=set(anims[n].get("tags") or [])
    print(n, "baked_motion" in tags, "tags", anims[n].get("tags"))
    if "baked_motion" not in tags:
        print("MISSING baked_motion on", n); ok=False
sys.exit(0 if ok else 1)
PY
'
# 12 chest_bounce_bake vs tease_holes_fix
step bash -c '
python3 - <<'"'"'PY'"'"'
import json,sys
bounced=["cleavage_beckon","chest_press_tease","lean_tease","lean_forward","predator_lean_in","kneel_sit_back_beckon","bend_forward_wink","tease_arms_crossed_lift","tease_hipsway_chest_press","squeeze_hands_press_tease","squeeze_seated_lip_bite"]
holefix=["squeeze_bent_over_cleavage","squeeze_chest_push_shimmy"]
bad=[]
for n in bounced:
    j=json.load(open(f"assets/generated/{n}/{n}.json"))
    has_b="chest_bounce_bake" in j
    print(n, "chest_bounce_bake", has_b)
    if not has_b: bad.append(n+":missing_bake")
for n in holefix:
    j=json.load(open(f"assets/generated/{n}/{n}.json"))
    has_h="tease_holes_fix" in j
    has_b="chest_bounce_bake" in j
    print(n, "tease_holes_fix", has_h, "chest_bounce_bake", has_b)
    if not has_h: bad.append(n+":missing_holes")
    if has_b: bad.append(n+":unexpected_bake")
# baked_motion on all 11+2+finger_wag
m=json.load(open("assets/generated/manifest.json"))
anims={a["name"]:a for a in m["animations"]}
for n in bounced+holefix+["finger_wag_tease"]:
    tags=set(anims[n].get("tags") or [])
    if "baked_motion" not in tags:
        print("MISSING baked_motion tag:", n); bad.append(n+":tag")
    else:
        print(n, "baked_motion OK")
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
# 16 test
step $C test --workspace --locked --no-fail-fast -j 2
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
