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
step bash -c 'n=$(grep -c "^\[clips\.[^.]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 258 ]'
# 3 json clip count
step bash -c 'n=$(python3 -c "import json; print(len(json.load(open(\"assets/generated/manifest.json\"))[\"animations\"]))"); echo "json_clips=$n"; [ "$n" -eq 258 ]'
# 4 drool present
step bash -c 'rg -q "\[clips\.thirsty_pant_drool_lean\]" assets/generated/manifest.toml && rg -q "\"name\": \"thirsty_pant_drool_lean\"" assets/generated/manifest.json && echo "drool present"'
# 5 lonely clips present
step bash -c 'for c in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention; do rg -q "\[clips\.$c\]" assets/generated/manifest.toml && rg -q "\"name\": \"$c\"" assets/generated/manifest.json || exit 1; done; echo "4 lonely present"'
# 6 exactly 3 thirsty_pant_drool_lean files vs origin/main
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 3 ]'
# 7 only intended thirsty_pant_drool_lean paths
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "^assets/generated/thirsty_pant_drool_lean/" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only intended thirsty_pant_drool_lean paths"'
# 8 no asset deletes/renames
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
# 9 no Rust / Cargo / perch_sit / manifests changes
step bash -c 'git diff --name-only origin/main...HEAD | grep -qiE "\.rs$|Cargo\.(toml|lock)|perch_sit|manifest\.(json|toml)" && exit 1 || echo "no Rust/Cargo/perch_sit/manifest vs main"'
# 10 thirsty assets actually changed
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/thirsty_pant_drool_lean && { echo "unchanged: thirsty_pant_drool_lean"; exit 1; }; echo "thirsty_pant_drool_lean assets changed"'
# 11 manifests identical to origin/main
step bash -c 'git diff --quiet origin/main...HEAD -- assets/generated/manifest.json assets/generated/manifest.toml && echo "manifests untouched" || { echo "manifests changed unexpectedly"; exit 1; }'
# 12 fmt
step $C fmt --all -- --check
# 13 clippy
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
# 14 build
step $C build --workspace --locked -j 2
# wait for disk before tests
for i in $(seq 1 180); do a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 10 ] && break; echo "  waiting for disk (${a}G) $(date +%T)"; sleep 60; done
# 15 test
step $C test --workspace --locked --no-fail-fast -j 2
# 16 pytest
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
# 17 lfs fsck
step git lfs fsck
# 18 file count >= main
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only origin/main assets art | wc -l); echo "files $n vs main $m"; [ "$n" -ge "$m" ]'
# 19 no oversized
step bash -c 'big=$(find assets art -type f -size +1023M 2>/dev/null); [ -z "$big" ] || { echo "$big"; exit 1; }; echo "no oversized asset files"'
# optional report-only: sha256 fields vs file hashes
echo "=== optional sha256 report (not a gate fail) ==="
python3 - <<'PY' || true
import json, hashlib, os
p="assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean.json"
d=json.load(open(p))
mc=d.get("matte_clean") or {}
sheet="assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean_sheet.png"
mp4="assets/generated/thirsty_pant_drool_lean/thirsty_pant_drool_lean.mp4"
def sha(path):
    h=hashlib.sha256()
    with open(path,"rb") as f:
        for chunk in iter(lambda: f.read(1<<20), b""):
            h.update(chunk)
    return h.hexdigest()
ss=sha(sheet); sm=sha(mp4)
print("file sheet_sha256", ss)
print("json matte_clean.sheet_sha256", mc.get("sheet_sha256"))
print("sheet match", ss == mc.get("sheet_sha256"))
print("file mp4_sha256", sm)
print("json matte_clean.source_sha256", mc.get("source_sha256"))
print("source match", sm == mc.get("source_sha256"))
print("mp4 size", os.path.getsize(mp4), "video.bytes", (d.get("video") or {}).get("bytes"))
print("bytes match", os.path.getsize(mp4) == (d.get("video") or {}).get("bytes"))
PY
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
[ "$F" -eq 0 ]
