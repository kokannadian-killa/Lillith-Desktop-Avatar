#!/usr/bin/env bash
# Builds the Lillith debug APK (arm64-v8a) without Gradle:
#   cargo (Rust engine .so) + CMake/NDK (llama.cpp shim .so)
#   + clips + voice models (assets/, stored uncompressed)
#   + javac/d8 (Java shell) + aapt2 (manifest/resources) + zipalign/apksigner.
#
# Usage: android/build-apk.sh            (from anywhere in the repo)
# Env (defaults in brackets):
#   ANDROID_HOME     Android SDK with platforms;android-34, build-tools;34.0.0,
#                    ndk;27.2.12479018, cmake;3.22.1      [$ANDROID_SDK_ROOT]
#   JAVA_HOME        JDK 17                               [from PATH]
#   LLAMA_CPP_DIR    llama.cpp checkout (tag below). If unset, it is cloned
#                    once into $OUT/llama.cpp (build-time only; the app
#                    itself never touches the network).
#   CARGO_TARGET_DIR Rust target dir                      [<repo>/target]
#   OUT              build output dir                     [$CARGO_TARGET_DIR/apk]
#   (needs python3 for zip packaging)
#   CARGO            cargo 1.89+ with the aarch64-linux-android std installed
#                    (rustup target add aarch64-linux-android)   [cargo]
# Voice (Ko's cloned voice, optional offline STT, from the lillith-voice kit; see
# tools/lillith-voice/android/ANDROID_ASSETS.md). Everything ships inside the
# APK under assets/voice/; nothing is downloaded at runtime.
#   LILLITH_VOICE         1 = bundle the voice models (required), 0 = build without voice  [1]
#   LILLITH_VOICE_MODELS  unpacked kit models dir (the release tarball's
#                         tools/lillith-voice/models)  [first of <repo>/tools/lillith-voice/models,
#                         ~/.local/share/lillith-voice/models that has SHA256SUMS]
#   LILLITH_VOICE_FLAVOR  quality = fp32 flow_lm_main (recommended, ANDROID_ASSETS.md)
#                         small   = int8 flow_lm_main (experimental: can cut lines short)  [quality]
#   LILLITH_VOICE_STT     1 = also pack whisper tiny.en + silero VAD (mic STT; the app has
#                         no mic permission or STT runtime yet), 0 = none   [0]
#   LILLITH_VOICE_KOKORO  1 = also ship the Kokoro p1 fallback (+353 MB; no Android
#                         runtime or espeak-ng G2P for it yet)   [0]
#   ORT_AAR               onnxruntime-android-$ORT_VERSION.aar for the voice runtime (ONNX
#                         Runtime Java API + arm64 .so). If unset it is fetched once from
#                         Maven Central into $OUT/dl (build time only) and SHA256-checked.
#                         Its manifest is NOT merged and its 1DS telemetry classes are not
#                         packaged (they need INTERNET, which the app does not have).
# Clip pack (an APK must stay under ~1 GB to upload; see android/clip-pack.py):
#   LILLITH_CLIP_PACK_MB  0 = every clip inside the APK; N = move ~N MB of tease clips into
#                         $OUT/$LILLITH_CLIP_PACK_NAME, which the app downloads once from the
#                         GitHub release (Setup > "Rest of her clips"), checks and unpacks  [0]
#   LILLITH_CLIP_PACK_REPO / LILLITH_CLIP_PACK_TAG  release it is published on (required with MB)
#   LILLITH_CLIP_PACK_NAME  release asset name   [lillith-clip-pack.zip]
#   LILLITH_CLIP_PACK_PIECE_MB  split the pack into ~N MiB pieces when larger [50]; 0 = never
#                         split. Pieces are $NAME.part1, .part2, ... (check-release-zip layout).
#   STAGE_ONLY=1          only stage assets (clips + voice) into $OUT/stage and list
#                         them; needs no SDK/NDK/cargo
set -euo pipefail

LLAMA_CPP_TAG=b11829
# A11: the commit that tag b11829 pointed at. Tags can be moved, so the
# checkout is checked against this commit before it is built.
LLAMA_CPP_COMMIT=184f6536024668e8908ab8c86033d56708e62b40
API=26
TARGET_SDK=34
BUILD_TOOLS=34.0.0
NDK_VER=27.2.12479018
CMAKE_VER=3.22.1
# ONNX Runtime for the cloned voice (same version as the desktop kit's onnxruntime wheel)
ORT_VERSION=1.31.0
ORT_AAR_SHA256=72683787a80d0608a3121b967d8e1239aef48286826661c953211626690540a7

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/.." && pwd)"
STAGE_ONLY="${STAGE_ONLY:-0}"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
[ -n "$SDK" ] || [ "$STAGE_ONLY" = 1 ] || { echo "set ANDROID_HOME to your Android SDK" >&2; exit 1; }
NDK="${ANDROID_NDK_HOME:-$SDK/ndk/$NDK_VER}"
BT="$SDK/build-tools/$BUILD_TOOLS"
PLATFORM_JAR="$SDK/platforms/android-$TARGET_SDK/android.jar"
CMAKE_BIN="$SDK/cmake/$CMAKE_VER/bin"
CARGO="${CARGO:-cargo}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO/target}"
OUT="${OUT:-$CARGO_TARGET_DIR/apk}"
JAVAC="${JAVA_HOME:+$JAVA_HOME/bin/}javac"
KEYTOOL="${JAVA_HOME:+$JAVA_HOME/bin/}keytool"
LLVM="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
# d8/apksigner are shell wrappers that exec `java` from PATH.
[ -n "${JAVA_HOME:-}" ] && export PATH="$JAVA_HOME/bin:$PATH"

if [ "$STAGE_ONLY" != 1 ]; then
  for f in "$NDK" "$BT/aapt" "$BT/aapt2" "$BT/d8" "$BT/zipalign" "$BT/apksigner" "$PLATFORM_JAR" "$CMAKE_BIN/cmake"; do
    [ -e "$f" ] || { echo "missing: $f (see android/INSTALL-android.md)" >&2; exit 1; }
  done
fi

# ── voice: locate + verify the kit models before any long build step ──
VOICE="${LILLITH_VOICE:-1}"
VOICE_FLAVOR="${LILLITH_VOICE_FLAVOR:-quality}"
VOICE_STT="${LILLITH_VOICE_STT:-0}"
VOICE_KOKORO="${LILLITH_VOICE_KOKORO:-0}"
LINK_ASSETS="$REPO/tools/lillith-voice/android/link_assets.sh"
VOICE_MODELS=""
if [ "$VOICE" = 1 ]; then
  case "$VOICE_FLAVOR" in quality|small) ;; *) echo "LILLITH_VOICE_FLAVOR must be quality or small" >&2; exit 1;; esac
  for d in "${LILLITH_VOICE_MODELS:-}" "$REPO/tools/lillith-voice/models" "$HOME/.local/share/lillith-voice/models"; do
    if [ -n "$d" ] && [ -f "$d/SHA256SUMS" ]; then VOICE_MODELS="$(cd "$d" && pwd)"; break; fi
  done
  if [ -z "$VOICE_MODELS" ]; then
    echo "voice models not found. Unpack the voice kit (lillith-voice-kit-*.tar.xz) and set" >&2
    echo "LILLITH_VOICE_MODELS=<kit>/tools/lillith-voice/models, or LILLITH_VOICE=0 to build without voice." >&2
    exit 1
  fi
  # Exact file list (relative to models/): ANDROID_ASSETS.md sections 1 + 2.
  VOICE_FILES="pocket/text_conditioner.onnx pocket/flow_lm_flow.onnx pocket/mimi_decoder.onnx
    pocket/tokenizer.model pocket/bundle.json pocket/bos_before_voice.npy pocket/voices/lillith.npy"
  if [ "$VOICE_FLAVOR" = quality ]; then VOICE_FILES="$VOICE_FILES pocket/flow_lm_main.onnx"
  else VOICE_FILES="$VOICE_FILES pocket/flow_lm_main_int8.onnx"; fi
  [ "$VOICE_STT" = 1 ] && VOICE_FILES="$VOICE_FILES stt/silero_vad.onnx stt/tiny.en-encoder.int8.onnx
    stt/tiny.en-decoder.int8.onnx stt/tiny.en-tokens.txt"
  [ "$VOICE_KOKORO" = 1 ] && VOICE_FILES="$VOICE_FILES kokoro-v1.0.onnx voices-v1.0.bin"
  echo "==> voice: verifying $(echo $VOICE_FILES | wc -w) models in $VOICE_MODELS ($VOICE_FLAVOR, stt=$VOICE_STT, kokoro=$VOICE_KOKORO)"
  ( cd "$VOICE_MODELS"
    for f in $VOICE_FILES; do
      [ -f "$f" ] || { echo "voice model missing: $VOICE_MODELS/$f" >&2; exit 1; }
      grep -q "  $f\$" SHA256SUMS || { echo "no SHA256SUMS entry for $f" >&2; exit 1; }
    done
    for f in $VOICE_FILES; do grep "  $f\$" SHA256SUMS; done | sha256sum -c --quiet - ) ||
    { echo "voice models failed verification (see above)" >&2; exit 1; }
fi

mkdir -p "$OUT"
STAGE="$OUT/stage"
rm -rf "$STAGE"
mkdir -p "$STAGE/lib/arm64-v8a" "$STAGE/assets/generated" "$OUT/classes" "$OUT/dex"

# Clips + voice into $STAGE/assets (steps 3 + 4).
stage_assets() {
echo "==> 3/7 clips (assets/generated: manifest.toml + sheets, art unchanged)"
cp "$REPO/assets/generated/manifest.toml" "$STAGE/assets/generated/"
local skip="$OUT/clippack-skip.txt"; : > "$skip"
if [ "${LILLITH_CLIP_PACK_MB:-0}" != 0 ]; then
  : "${LILLITH_CLIP_PACK_REPO:?set LILLITH_CLIP_PACK_REPO (owner/repo of the release)}"
  : "${LILLITH_CLIP_PACK_TAG:?set LILLITH_CLIP_PACK_TAG (release tag)}"
  local pname="${LILLITH_CLIP_PACK_NAME:-lillith-clip-pack.zip}"
  # ~50 MiB pieces (Arch installer size). 0 = never split (legacy single zip only).
  local piece_bytes=$(( ${LILLITH_CLIP_PACK_PIECE_MB:-50} * 1024 * 1024 ))
  python3 "$HERE/clip-pack.py" select "$REPO/assets/generated" "$LILLITH_CLIP_PACK_MB" > "$OUT/clippack-clips.txt"
  mkdir -p "$STAGE/assets/clippack"
  python3 "$HERE/clip-pack.py" pack "$REPO/assets/generated" "$OUT/clippack-clips.txt" \
    "$OUT/$pname" "$STAGE/assets/clippack/files.list"
  sed 's/^[0-9a-f]*  /.\//' "$STAGE/assets/clippack/files.list" > "$skip"
  local pack_size pack_sha pieces_n=0
  pack_size=$(stat -c %s "$OUT/$pname")
  pack_sha=$(sha256sum "$OUT/$pname" | cut -d' ' -f1)
  if [ "$piece_bytes" -gt 0 ] && [ "$pack_size" -gt "$piece_bytes" ]; then
    python3 "$HERE/clip-pack.py" split "$OUT/$pname" "$piece_bytes" "$STAGE/assets/clippack/pieces.list"
    local joined
    joined=$(python3 - "$STAGE/assets/clippack/pieces.list" "$OUT" <<'PY'
import hashlib, os, sys
lst, out = sys.argv[1], sys.argv[2]
h = hashlib.sha256()
for line in open(lst):
    line = line.strip()
    if not line or line.startswith("#"):
        continue
    _sha, _size, name = line.split()
    with open(os.path.join(out, name), "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
print(h.hexdigest())
PY
)
    [ "$joined" = "$pack_sha" ] || { echo "clip pack pieces don't join to $pname" >&2; exit 1; }
    python3 "$REPO/tools/check-release-zip.py" "$OUT/$pname.part1"
    pieces_n=$(grep -c . "$STAGE/assets/clippack/pieces.list" || true)
    local f sz
    for f in "$OUT/$pname".part[0-9]*; do
      sz=$(stat -c %s "$f")
      [ "$sz" -lt $((1024*1024*1024)) ] || { echo "release asset too big: $f ($sz)" >&2; exit 1; }
    done
    echo "    clip pack: $(wc -l < "$OUT/clippack-clips.txt") clips, $pack_size bytes -> $pieces_n x ~$((piece_bytes/1024/1024)) MiB pieces under $OUT/"
  else
    : > "$STAGE/assets/clippack/pieces.list"
    [ "$pack_size" -lt $((1024*1024*1024)) ] || { echo "clip pack $pname is >= 1 GiB; raise LILLITH_CLIP_PACK_MB or set LILLITH_CLIP_PACK_PIECE_MB" >&2; exit 1; }
    python3 "$REPO/tools/check-release-zip.py" "$OUT/$pname"
    echo "    clip pack: $(wc -l < "$OUT/clippack-clips.txt") clips, $(du -h "$OUT/$pname" | cut -f1) -> $OUT/$pname (single file)"
  fi
  {
    echo "# written by android/build-apk.sh: the clips that are not inside this APK"
    echo "repo=$LILLITH_CLIP_PACK_REPO"
    echo "tag=$LILLITH_CLIP_PACK_TAG"
    echo "asset=$pname"
    echo "size=$pack_size"
    echo "sha256=$pack_sha"
    echo "clips=$(wc -l < "$OUT/clippack-clips.txt")"
    echo "total_clips=$(grep -c '^\[clips\.[^].]*\]$' "$REPO/assets/generated/manifest.toml")"
    echo "pieces=$pieces_n"
  } > "$STAGE/assets/clippack/clippack.properties"
fi

# sheets at any depth (layered-art layers/*.png too) + the layered-art sidecars (<clip>.layers.json)
( cd "$REPO/assets/generated" && find . -path '*/frames' -prune -o -type f \( -name '*.png' -o -name '*.layers.json' \) -print ) |
  { grep -vxF -f "$skip" || true; } |
  while read -r f; do

    mkdir -p "$STAGE/assets/generated/$(dirname "$f")"
    cp "$REPO/assets/generated/$f" "$STAGE/assets/generated/$f"
  done
# every sheet and sidecar is either in the APK or in the clip pack, none lost or doubled
local want_n have_n pack_n=0
want_n=$( cd "$REPO/assets/generated" && find . -path '*/frames' -prune -o -type f \( -name '*.png' -o -name '*.layers.json' \) -print | wc -l)
have_n=$(find "$STAGE/assets/generated" -type f ! -name manifest.toml | wc -l)
[ -f "$STAGE/assets/clippack/files.list" ] && pack_n=$(grep -c . "$STAGE/assets/clippack/files.list")
[ "$((have_n + pack_n))" = "$want_n" ] ||
  { echo "clip files: $have_n in the APK + $pack_n in the pack != $want_n in assets/generated" >&2; exit 1; }
for f in $( cd "$REPO/assets/generated" && find . -name '*.layers.json' ); do
  [ -f "$STAGE/assets/generated/$f" ] || grep -q "  ${f#./}\$" "$STAGE/assets/clippack/files.list" 2>/dev/null ||
    { echo "layered-art sidecar $f is neither in the APK nor in the pack" >&2; exit 1; }
done
echo "    clips: $have_n files in the APK (incl. $(find "$STAGE/assets/generated" -name '*.layers.json' | wc -l) layered-art sidecars), $pack_n in the pack"

if [ "$VOICE" != 1 ]; then
  echo "==> 4/7 voice: skipped (LILLITH_VOICE=0): the app will log that it has no voice models"
  return
fi
echo "==> 4/7 voice (assets/voice: cloned 'lillith' Pocket TTS$([ "$VOICE_STT" = 1 ] && echo ', STT'); stored uncompressed)"
local stt_flag=""; [ "$VOICE_STT" = 1 ] || stt_flag="--no-stt"
LILLITH_VOICE_MODELS="$VOICE_MODELS" LINK_KOKORO="$VOICE_KOKORO" \
  bash "$LINK_ASSETS" "$STAGE/assets" "$VOICE_FLAVOR" $stt_flag
[ "$VOICE_STT" = 1 ] || rmdir "$STAGE/assets/voice/stt" 2>/dev/null || true   # no empty stt/ in the APK
# Extra voice embeddings from the repo kit (voices/*.npy): Candi (the default "lillith" voice) and the
# other selectable voices. voices/lillith.npy (the previous Android voice) stays packed from the models.
for v in candi bimbo_carolin bimbo_maya bimbo_valerie bimbo_eve carolin maya valerie eve alea; do
  src="$REPO/tools/lillith-voice/voices/$v.npy"
  [ -f "$src" ] || { echo "voice embedding missing: $src" >&2; exit 1; }
  mkdir -p "$STAGE/assets/voice/pocket/voices"
  cp "$src" "$STAGE/assets/voice/pocket/voices/$v.npy"
done
# Sound clips and performed scenes (IMA ADPCM, android/sfx-encode.py), installed with the voice files.
mkdir -p "$STAGE/assets/voice/sfx"
cp "$REPO"/android/app/assets/sfx/sfx_*.adpcm "$STAGE/assets/voice/sfx/"
# link_assets.sh makes symlinks; turn them into hard links (no extra disk) or
# copies, so aapt2 packages real files whatever it does with links.
find "$STAGE/assets/voice" -type l | while read -r l; do
  t="$(readlink -f "$l")"; rm "$l"; ln "$t" "$l" 2>/dev/null || cp "$t" "$l"
done
# SHA256SUMS (paths relative to assets/voice/) drives AssetInstaller's
# first-run copy + check. Kokoro files live under voice/kokoro/.
( cd "$VOICE_MODELS"
  for f in $VOICE_FILES; do
    case "$f" in pocket/*|stt/*) dst="$f";; *) dst="kokoro/$f";; esac
    printf '%s  %s\n' "$(grep "  $f\$" SHA256SUMS | cut -d' ' -f1)" "$dst"
  done ) > "$STAGE/assets/voice/SHA256SUMS"
( cd "$STAGE/assets/voice" && find pocket/voices sfx -type f | sort | while read -r f; do
    grep -q "  $f\$" SHA256SUMS || printf '%s  %s\n' "$(sha256sum "$f" | cut -d' ' -f1)" "$f"
  done ) >> "$STAGE/assets/voice/SHA256SUMS"
cat > "$STAGE/assets/voice/voice.properties" <<EOF
# written by android/build-apk.sh
flavor=$VOICE_FLAVOR
cloned_voice=lillith
stt=$VOICE_STT
kokoro_p1=$VOICE_KOKORO
fallback=$([ "$VOICE_KOKORO" = 1 ] && echo kokoro-p1 || echo android-tts)
EOF
( cd "$STAGE/assets/voice" && sha256sum -c --quiet SHA256SUMS ) ||
  { echo "staged voice assets don't match SHA256SUMS" >&2; exit 1; }
[ "$(find "$STAGE/assets/voice" -type f ! -name SHA256SUMS ! -name voice.properties | wc -l)" = \
  "$(wc -l < "$STAGE/assets/voice/SHA256SUMS")" ] || { echo "stray files in assets/voice" >&2; exit 1; }
echo "    voice: $(wc -l < "$STAGE/assets/voice/SHA256SUMS") files, $(du -shL "$STAGE/assets/voice" | cut -f1)"
}

if [ "$STAGE_ONLY" = 1 ]; then
  stage_assets
  echo "==> staged (STAGE_ONLY=1): $STAGE/assets"
  [ -d "$STAGE/assets/voice" ] && ( cd "$STAGE/assets" && find voice -type f -printf '%10s  %p\n' | sort -k2 )
  echo "clips: $(find "$STAGE/assets/generated" -type f | wc -l) files, $(du -sh "$STAGE/assets/generated" | cut -f1)"
  exit 0
fi

echo "==> 1/7 Rust engine (liblillith_android.so)"
# A6: the workspace needs Rust 1.89 (rusqlite 0.41). Say so plainly instead
# of failing later inside cargo.
if ! command -v "$CARGO" >/dev/null 2>&1; then
  echo "cargo not found ($CARGO): install Rust 1.89+ (rustup) or set CARGO to a cargo 1.89+ that has the aarch64-linux-android std" >&2
  exit 1
fi
rustv="$("$CARGO" --version 2>/dev/null | awk '{print $2}' || true)"
if [ -z "$rustv" ] || [ "$(printf '%s\n1.89.0\n' "$rustv" | sort -V | head -n1)" != 1.89.0 ]; then
  echo "Rust ${rustv:-unknown} is too old for this build, need 1.89+ (set CARGO to a cargo 1.89+ that has the aarch64-linux-android std)" >&2
  exit 1
fi
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$LLVM/aarch64-linux-android$API-clang"
export CC_aarch64_linux_android="$LLVM/aarch64-linux-android$API-clang"
export AR_aarch64_linux_android="$LLVM/llvm-ar"
"$CARGO" build --locked --release -p lillith-android --target aarch64-linux-android \
  --manifest-path "$REPO/Cargo.toml"
cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/liblillith_android.so" "$STAGE/lib/arm64-v8a/"
"$LLVM/llvm-strip" --strip-unneeded "$STAGE/lib/arm64-v8a/liblillith_android.so"

echo "==> 2/7 llama.cpp shim (liblillith_llm.so, CPU, on-device)"
LLAMA_CPP_DIR="${LLAMA_CPP_DIR:-$OUT/llama.cpp}"
if [ ! -f "$LLAMA_CPP_DIR/include/llama.h" ]; then
  git clone --depth 1 --branch "$LLAMA_CPP_TAG" https://github.com/ggml-org/llama.cpp "$LLAMA_CPP_DIR"
fi
# A11: refuse a llama.cpp checkout that is not the pinned commit (a moved
# tag, or a different LLAMA_CPP_DIR). Nothing is deleted; the build stops.
# GIT_DIR, GIT_WORK_TREE and similar variables from the environment must not
# point these checks at another repository, and replace refs must not swap
# the checked-out tree.
llama_git() {
  env -u GIT_DIR -u GIT_WORK_TREE -u GIT_COMMON_DIR -u GIT_INDEX_FILE \
    -u GIT_OBJECT_DIRECTORY -u GIT_ALTERNATE_OBJECT_DIRECTORIES \
    -u GIT_REPLACE_REF_BASE -u GIT_NAMESPACE -u GIT_CEILING_DIRECTORIES \
    -u GIT_CONFIG -u GIT_CONFIG_GLOBAL -u GIT_CONFIG_SYSTEM -u GIT_CONFIG_COUNT \
    -u GIT_CONFIG_PARAMETERS -u GIT_CONFIG_NOSYSTEM \
    git --no-replace-objects -C "$LLAMA_CPP_DIR" "$@"
}
llama_refuse() {
  echo "llama.cpp at $LLAMA_CPP_DIR: $1; expected a clean git checkout of $LLAMA_CPP_TAG commit $LLAMA_CPP_COMMIT (a source archive without .git is refused)" >&2
  exit 1
}
llama_head="$(llama_git rev-parse HEAD 2>/dev/null || true)"
if [ "$llama_head" != "$LLAMA_CPP_COMMIT" ]; then
  echo "llama.cpp at $LLAMA_CPP_DIR is ${llama_head:-not a git checkout}, expected $LLAMA_CPP_TAG commit $LLAMA_CPP_COMMIT" >&2
  exit 1
fi
# The directory itself must be the checkout, not a plain folder inside
# another repository (rev-parse walks up to a parent .git).
llama_top="$(llama_git rev-parse --show-toplevel 2>/dev/null || true)"
if [ -z "$llama_top" ] || [ "$(cd "$llama_top" && pwd -P)" != "$(cd "$LLAMA_CPP_DIR" && pwd -P)" ]; then
  llama_refuse "is not the top of its own git checkout"
fi
# A reused checkout must hold exactly the pinned commit: no modified,
# staged, deleted or untracked files (ignored build output excepted), no
# assume-unchanged / skip-worktree flags that hide changes, and no tracked
# path replaced by a symlink.
llama_dirty="$(llama_git status --porcelain --untracked-files=all 2>/dev/null)" || llama_refuse "git status failed"
[ -z "$llama_dirty" ] || llama_refuse "has modified or untracked files: $(printf '%s' "$llama_dirty" | head -5 | tr '\n' ' ')"
llama_git diff --quiet --cached "$LLAMA_CPP_COMMIT" -- || llama_refuse "its index differs from the pinned commit"
llama_git diff --quiet "$LLAMA_CPP_COMMIT" -- || llama_refuse "its files differ from the pinned commit"
llama_flags="$(llama_git ls-files -v | grep -v '^H ' || true)"
[ -z "$llama_flags" ] || llama_refuse "has assume-unchanged or skip-worktree entries: $(printf '%s' "$llama_flags" | head -5 | tr '\n' ' ')"
# find takes its paths before the expression, so the tracked paths go in
# front of -maxdepth/-type (handed over by sh -c, which puts them right
# after "find -P"). A find error stops the build instead of being hidden.
# llama.cpp 184f6536 has no tracked symlinks (git ls-tree mode 120000), so
# every symlink found here is refused.
llama_links="$(cd "$LLAMA_CPP_DIR" && llama_git ls-files -z | xargs -0 -r -n 200 sh -c 'find -P "$@" -maxdepth 0 -type l -print' find)" || llama_refuse "could not check its tracked paths for symlinks"
[ -z "$llama_links" ] || llama_refuse "has tracked paths that are symlinks: $(printf '%s' "$llama_links" | head -5 | tr '\n' ' ')"
llama_sub="$(llama_git submodule status --recursive 2>/dev/null || true)"
if printf '%s\n' "$llama_sub" | grep -q '^[+-U]'; then
  llama_refuse "has a submodule that is not at its recorded commit"
fi
"$CMAKE_BIN/cmake" -S "$HERE/llm" -B "$OUT/build-llm" -G Ninja \
  -DCMAKE_MAKE_PROGRAM="$CMAKE_BIN/ninja" \
  -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM="android-$API" \
  -DCMAKE_BUILD_TYPE=Release -DLLAMA_CPP_DIR="$LLAMA_CPP_DIR" >/dev/null
"$CMAKE_BIN/ninja" -j "${NINJA_JOBS:-2}" -C "$OUT/build-llm" lillith_llm
cp "$OUT/build-llm/liblillith_llm.so" "$STAGE/lib/arm64-v8a/"
"$LLVM/llvm-strip" --strip-unneeded "$STAGE/lib/arm64-v8a/liblillith_llm.so"
# Chat never touches the network: the llama.cpp shim must not even link a socket call.
llm_net=$("$LLVM/llvm-nm" -D --undefined-only "$STAGE/lib/arm64-v8a/liblillith_llm.so" |
  awk '{print $NF}' | sed 's/@.*//' |
  grep -xE 'socket|connect|bind|listen|accept4?|getaddrinfo|gethostbyname2?|send(to|msg)?|recv(from|msg)?' || true)
[ -z "$llm_net" ] || { echo "liblillith_llm.so links network calls: $llm_net" >&2; exit 1; }

echo "==> 2b/7 ONNX Runtime $ORT_VERSION (cloned voice runtime: Java API + arm64 .so, no telemetry)"
ORT_AAR="${ORT_AAR:-}"
if [ -z "$ORT_AAR" ]; then
  ORT_AAR="$OUT/dl/onnxruntime-android-$ORT_VERSION.aar"
  if [ ! -f "$ORT_AAR" ]; then
    mkdir -p "$OUT/dl"
    curl -fL --retry 3 -o "$ORT_AAR.part" \
      "https://repo1.maven.org/maven2/com/microsoft/onnxruntime/onnxruntime-android/$ORT_VERSION/onnxruntime-android-$ORT_VERSION.aar"
    mv "$ORT_AAR.part" "$ORT_AAR"
  fi
fi
echo "$ORT_AAR_SHA256  $ORT_AAR" | sha256sum -c --quiet - ||
  { echo "ORT AAR checksum mismatch: $ORT_AAR (want $ORT_AAR_SHA256)" >&2; exit 1; }
rm -rf "$OUT/ort" && mkdir -p "$OUT/ort/classes"
unzip -q "$ORT_AAR" classes.jar 'jni/arm64-v8a/*' -d "$OUT/ort"
# Only the inference API: drop the Android 1DS telemetry uploader (ai.onnxruntime.telemetry.*,
# TelemetryInitializer). The AAR's manifest (INTERNET, ACCESS_NETWORK_STATE, that provider)
# is never merged; the voice also calls OrtEnvironment.setTelemetry(false).
( cd "$OUT/ort/classes" && unzip -q ../classes.jar 'ai/*' -x 'ai/onnxruntime/telemetry/*' \
    'ai/onnxruntime/TelemetryInitializer*' )
if [ "$VOICE" = 1 ]; then
  cp "$OUT/ort/jni/arm64-v8a/libonnxruntime.so" "$OUT/ort/jni/arm64-v8a/libonnxruntime4j_jni.so" \
    "$STAGE/lib/arm64-v8a/"
else
  echo "    LILLITH_VOICE=0: ONNX Runtime .so not packaged (no cloned voice to run)"
fi

stage_assets

echo "==> 5/7 Java shell (javac + d8)"
# Chat code never reaches the network or the downloader (any build): no java.net, no
# android.net, no ClipPack / ModelDownload / ModelService from the chat path.
# android.net.Uri is the Storage Access Framework document URI used to export
# a chat to a folder the user picks. It is not a socket and is allowed.
chat_net=$(cd "$HERE/app/src/com/kokannadian/lillith" &&
  grep -nE 'java\.net\.|android\.net\.|HttpURLConnection|okhttp|Socket|ClipPack|ModelDownload|ModelService' \
    ChatActivity.java LocalLlm.java ChatTemplate.java ModelConfig.java LlmConfig.java ModelfileActivity.java \
    LillithApp.java chat/*.java   | grep -vE 'android\.net\.Uri' || true)
[ -z "$chat_net" ] || { echo "chat code references the network or the downloader: $chat_net" >&2; exit 1; }
! grep -qE '#include <(sys/socket|netdb|netinet/[a-z]+|arpa/inet)\.h>|curl' "$HERE/llm/lillith_llm.c" ||
  { echo "lillith_llm.c includes network headers" >&2; exit 1; }
rm -rf "$OUT/classes" "$OUT/dex" && mkdir -p "$OUT/classes" "$OUT/dex"
# Developer drawer build flag (DevFlags.DEV_DRAWER, committed false). Only LILLITH_DEV_DRAWER=1 turns it
# on, and only for this build: the source file is restored right after javac. Never set for a shipped APK.
DEV_FLAGS_SRC="$HERE/app/src/com/kokannadian/lillith/DevFlags.java"
DEV_FLAGS_FLIPPED=0
if [ "${LILLITH_DEV_DRAWER:-0}" = 1 ] && [ -f "$DEV_FLAGS_SRC" ]; then
  cp "$DEV_FLAGS_SRC" "$OUT/DevFlags.java.orig"
  sed -i 's/static final boolean DEV_DRAWER = false;/static final boolean DEV_DRAWER = true;/' "$DEV_FLAGS_SRC"
  DEV_FLAGS_FLIPPED=1
  echo "    LILLITH_DEV_DRAWER=1: developer drawer enabled for this build only"
fi
restore_dev_flags() { if [ "$DEV_FLAGS_FLIPPED" = 1 ]; then cp "$OUT/DevFlags.java.orig" "$DEV_FLAGS_SRC"; DEV_FLAGS_FLIPPED=0; fi; }
trap restore_dev_flags EXIT
find "$HERE/app/src" -name '*.java' > "$OUT/sources.txt"
# --release 8 gives javac the JDK's java.* (android.jar lacks the
# LambdaMetafactory javac needs); d8 desugars lambdas for API 26.
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -classpath "$PLATFORM_JAR:$OUT/ort/classes" \
  -d "$OUT/classes" @"$OUT/sources.txt"
restore_dev_flags
python3 "$HERE/check-recursion.py" "$OUT/classes" "${JAVA_HOME:+$JAVA_HOME/bin/}javap"
if find "$OUT/ort/classes" -path '*telemetry*' -o -name 'TelemetryInitializer*' | grep -q .; then
  echo "ORT telemetry classes would be packaged" >&2; exit 1
fi
"$BT/d8" --release --min-api $API --lib "$PLATFORM_JAR" --output "$OUT/dex" \
  $(find "$OUT/classes" "$OUT/ort/classes" -name '*.class')

echo "==> 6/7 package (aapt2)"
rm -rf "$OUT/res-compiled" && mkdir -p "$OUT/res-compiled"
"$BT/aapt2" compile --dir "$HERE/app/res" -o "$OUT/res-compiled/res.zip"
MANIFEST="$HERE/app/AndroidManifest.xml"
if [ "${LILLITH_CLIP_PACK_MB:-0}" != 0 ]; then
  # clip-pack build: INTERNET for the one-time clip download only (ClipPackService ->
  # ClipPack.java), plus the foreground-service type and wake lock that keep it going
  # with the screen off.
  MANIFEST="$OUT/AndroidManifest.xml"
  sed 's#^\(    <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />\)$#\1\n    <uses-permission android:name="android.permission.INTERNET" />\n    <uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" />\n    <uses-permission android:name="android.permission.WAKE_LOCK" />\n    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />#' \
    "$HERE/app/AndroidManifest.xml" > "$MANIFEST"
  for perm in INTERNET FOREGROUND_SERVICE_DATA_SYNC WAKE_LOCK ACCESS_NETWORK_STATE; do
    grep -q "android.permission.$perm\"" "$MANIFEST" || { echo "could not add $perm for the clip pack" >&2; exit 1; }
  done
  # Network code may live only in the clip downloader.
  # A16: look in every sub-package too (qsec/, swarm/, chat/, ...). Only
  # the clip downloader itself, app/src/com/kokannadian/lillith/ClipPack.java, is exempt.
  # -R follows symlinked files and folders (javac does too); .kt and
  # upper-case extensions are included; WebView, DownloadManager and
  # HttpsURLConnection count as network code. grep exit 1 (no match) is
  # fine; any other error stops the build.
  net_rc=0
  net_all=$(cd "$HERE" && grep -RlE 'java\.net\.|javax\.net\.|android\.net\.http|openConnection|CustomTabsIntent|HttpURLConnection|HttpsURLConnection|okhttp|Socket|WebView|DownloadManager' \
    --include='*.java' --include='*.JAVA' --include='*.Java' --include='*.kt' --include='*.KT' --include='*.kts' app/src) || net_rc=$?
  if [ "$net_rc" -gt 1 ]; then
    echo "network-code check failed (grep exit $net_rc)" >&2
    exit 1
  fi
  net=$(printf '%s\n' "$net_all" | grep -vx 'app/src/com/kokannadian/lillith/ClipPack.java' || true)
  [ -z "$net" ] || { echo "network code outside ClipPack.java: $net" >&2; exit 1; }
fi
"$BT/aapt2" link -o "$OUT/unsigned.apk" -I "$PLATFORM_JAR" \
  --manifest "$MANIFEST" \
  --min-sdk-version $API --target-sdk-version $TARGET_SDK \
  -A "$STAGE/assets" -0 png -0 toml -0 onnx -0 bin -0 npy -0 model \
  "$OUT/res-compiled/res.zip"
# Add classes.dex and lib/ (python3 zipfile: no dependency on `zip`).
python3 - "$OUT/unsigned.apk" "$OUT/dex/classes.dex" "$STAGE" <<'PY'
import os, sys, zipfile
apk, dex, stage = sys.argv[1:4]
with zipfile.ZipFile(apk, "a", zipfile.ZIP_DEFLATED) as z:
    z.write(dex, "classes.dex")
    for root, _, files in os.walk(os.path.join(stage, "lib")):
        for f in files:
            full = os.path.join(root, f)
            z.write(full, os.path.relpath(full, stage))
PY

echo "==> 7/7 align + sign (debug key)"
KS="${DEBUG_KEYSTORE:-$OUT/debug.keystore}"
if [ ! -f "$KS" ]; then
  "$KEYTOOL" -genkeypair -keystore "$KS" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
fi
"$BT/zipalign" -p -f 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"
rm -f "$OUT/unsigned.apk"   # the APK is ~0.9 GB with voice: keep at most two copies on disk
"$BT/apksigner" sign --ks "$KS" --ks-pass pass:android --key-pass pass:android \
  --out "$OUT/lillith-debug-arm64.apk" "$OUT/aligned.apk"
"$BT/apksigner" verify "$OUT/lillith-debug-arm64.apk"
# Speaking only, fully offline: the APK must never ask for the network or the microphone.
# The one exception is a clip-pack build (LILLITH_CLIP_PACK_MB): INTERNET, used only by
# ClipPack.java for the one-time clip download (auto-started on first launch from the
# public release). A full APK must not have it.
# ACCESS_NETWORK_STATE is allowed only there too: the clip download asks before using mobile data.
FORBIDDEN="RECORD_AUDIO"
if [ "${LILLITH_CLIP_PACK_MB:-0}" = 0 ]; then
  FORBIDDEN="INTERNET|ACCESS_NETWORK_STATE|$FORBIDDEN"
  # and must not carry the downloader's settings either
  ! "$BT/aapt" list "$OUT/lillith-debug-arm64.apk" | grep -q '^assets/clippack/' ||
    { echo "assets/clippack/ in a full APK" >&2; exit 1; }
fi
if "$BT/aapt" dump permissions "$OUT/lillith-debug-arm64.apk" |
    grep -E "android.permission.($FORBIDDEN)"; then
  echo "forbidden permission in the APK (see above)" >&2; exit 1
fi
rm -f "$OUT/unsigned.apk" "$OUT/aligned.apk" "$OUT/lillith-debug-arm64.apk.idsig"
ls -lh "$OUT/lillith-debug-arm64.apk"
echo "APK: $OUT/lillith-debug-arm64.apk"
