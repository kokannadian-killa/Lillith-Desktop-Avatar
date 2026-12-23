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
# 4 drool present
step bash -c 'rg -q "\[clips\.thirsty_pant_drool_lean\]" assets/generated/manifest.toml && rg -q "\"name\": \"thirsty_pant_drool_lean\"" assets/generated/manifest.json && echo "drool present"'
# 5 all 7 lonely names present
step bash -c 'for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "7 lonely present"'
# 6 all 4 idle-tease-3 names present
step bash -c 'for c in idle_tease_deep_breath_hold idle_tease_collar_tug_smirk idle_tease_knee_sway_lip_trace idle_tease_heels_click_wink; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "4 idle-tease-3 present"'
# 7 exactly 12 lonely-perch-sev5 polish files vs origin/main
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 12 ]'
# 8 only those 4 clip paths
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "^assets/generated/(lonely_perch_kick_feet_tease|lonely_perch_leg_cross_tease|lonely_perch_over_shoulder|lonely_sit_edge_lean_attention)/" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only intended lonely-perch-sev5 paths"'
# 9 no asset deletes/renames
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
# 10 no Rust / Cargo / perch_sit / manifests changes
step bash -c 'git diff --name-only origin/main...HEAD | grep -qiE "\.rs$|Cargo\.(toml|lock)|perch_sit|manifest\.(json|toml)|generated_set\.rs|make_manifest_v2\.py" && exit 1 || echo "no Rust/Cargo/perch_sit/manifest vs main"'
# 11 polished changed; window/lie and drool identical
step bash -c '
for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention; do
  git diff --quiet origin/main...HEAD -- assets/generated/$c && { echo "unchanged: $c"; exit 1; }
done
for c in lonely_perch_window_lean lonely_perch_window_peek lonely_perch_lie_along thirsty_pant_drool_lean; do
  git diff --quiet origin/main -- assets/generated/$c || { echo "changed unexpectedly: $c"; exit 1; }
done
echo "4 polished changed; window/lie+drool identical"
'
# 12 manifests identical to origin/main
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/manifest.json assets/generated/manifest.toml && echo "manifests untouched" || { echo "manifests changed unexpectedly"; exit 1; }'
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
# 19 file count >= main
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only origin/main assets art | wc -l); echo "files $n vs main $m"; [ "$n" -ge "$m" ]'
# 20 no oversized
step bash -c 'big=$(find assets art -type f -size +1023M 2>/dev/null); [ -z "$big" ] || { echo "$big"; exit 1; }; echo "no oversized asset files"'
# optional report-only: matte_clean sha fields vs file hashes for the 4 polished clips
echo "=== optional matte_clean sha256 report (not a gate fail) ==="
python3 - <<'PY' || true
import json, hashlib, os
clips=["lonely_perch_kick_feet_tease","lonely_perch_leg_cross_tease","lonely_perch_over_shoulder","lonely_sit_edge_lean_attention"]
def sha(path):
    h=hashlib.sha256()
    with open(path,"rb") as f:
        for chunk in iter(lambda: f.read(1<<20), b""):
            h.update(chunk)
    return h.hexdigest()
for c in clips:
    p=f"assets/generated/{c}/{c}.json"
    d=json.load(open(p))
    mc=d.get("matte_clean") or {}
    sheet=f"assets/generated/{c}/{c}_sheet.png"
    mp4=f"assets/generated/{c}/{c}.mp4"
    ss=sha(sheet); sm=sha(mp4)
    print(c)
    print("  sheet match", ss == mc.get("sheet_sha256"), "json", (mc.get("sheet_sha256") or "")[:12], "file", ss[:12])
    print("  source match", sm == mc.get("source_sha256"), "json", (mc.get("source_sha256") or "")[:12], "file", sm[:12])
    print("  bytes match", os.path.getsize(mp4) == (d.get("video") or {}).get("bytes"), "size", os.path.getsize(mp4), "video.bytes", (d.get("video") or {}).get("bytes"))
PY
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
[ "$F" -eq 0 ]
