#!/bin/bash
# Stage /opt/lillith + /usr for lillith-bin: hardlinks from the worktree at $FULL, fresh release binaries.
set -euo pipefail
. /workspace/lillith/pkg-b76/env.sh
S=$W/srcroot; O=$S/opt/lillith; AIO=$WT/linux/aio
guard
rm -rf "$S"; mkdir -p "$O"
cd "$WT"
[ "$(git rev-parse HEAD)" = "$FULL" ] || { echo "worktree is not at $FULL"; exit 1; }
git diff --quiet HEAD || { echo "worktree has uncommitted changes"; exit 1; }
ct=$(git log -1 --format=%ct "$FULL")
for b in lillith lillith-settings examples/wizard; do
  [ "$(stat -c %Y "$REL/$b")" -gt "$ct" ] || { echo "$REL/$b is older than $SHORT: rebuild"; exit 1; }
done
git ls-tree -r -z --name-only "$FULL" | while IFS= read -r -d '' p; do
  case "$p" in
    master.zip|*/master.zip|tools/lillith-py/*|*/tests/fixtures/tls/*|crates/*|apps/*|android/*|windows/*|.github/*|Cargo.*|rustfmt.toml|install.bat|install.ps1|install.sh|.git*|*/.gitkeep) continue ;;
  esac
  case "${p,,}" in *.key|*.key.der|*.p12|*.pfx|*.pem|*.gguf|*.safetensors) echo "refusing $p"; exit 1 ;; esac
  mkdir -p "$O/$(dirname "$p")"; cp -P --preserve=mode,timestamps "$WT/$p" "$O/$p"
done
# art-kit/: README + the art tools (same as the Linux all-in-one zip). The README template was lost with
# /workspace/lillith/scratch; the 9e2446f package's art-kit/README.md (already rewritten for /opt) is used.
mkdir -p "$O/art-kit"
# (pkg-b76) the 9e2446f README isn't on the box any more: write a short one
cat > "$O/art-kit/README.md" <<'MD'
# Lillith art kit (optional)

The tools that made her clips, linked from /opt/lillith/tools: `tools/gen-kit`, `tools/slice-sheets`,
`tools/import-manifest`, `tools/video-pipeline` and `tools/matte-clean`. Lillith doesn't need them to run.
Pose Builder's cut-out model (isnet-anime.onnx) is bundled in /opt/lillith/models/rembg; no other model
weights are included and nothing is downloaded at run time. See /usr/share/doc/lillith-bin/INSTALL-arch.md.
MD
for d in tools/gen-kit tools/slice-sheets tools/import-manifest tools/video-pipeline tools/matte-clean; do
  [ -d "$O/$d" ] && { mkdir -p "$O/art-kit/tools"; ln -s "../../$d" "$O/art-kit/tools/$(basename $d)"; }
done
# Pose Builder's AI cut-out model: ONE copy, /opt/lillith/models/rembg (= U2NET_HOME; matte_model.py finds it
# relative to tools/video-pipeline). Verified against the size + sha256 pinned in matte_model.py.
# NEW in 3e60c3b: staged by the repo's own tools/release/stage-matte-model.sh (checks MODEL_SIZE + MODEL_SHA256
# from matte_model.py; source /workspace/lillith/matte-dl/isnet-anime.onnx; hardlink when possible).
MODEL=$L/matte-dl/isnet-anime.onnx
[ "$(stat -c %s "$MODEL")" = 176069933 ] || { echo "isnet-anime.onnx: wrong size $(stat -c %s "$MODEL")"; exit 1; }
case "$(sha256sum "$MODEL" | cut -d' ' -f1)" in f15622d8*6e99) ;; *) echo "isnet-anime.onnx: sha256 not f15622d8...6e99"; exit 1 ;; esac
LILLITH_MATTE_MODEL="$MODEL" bash "$WT/tools/release/stage-matte-model.sh" "$O/models"
r=$(env -u U2NET_HOME PYTHONUSERBASE="$(python3 -m site --user-base)" HOME=/nonexistent python3 "$O/tools/video-pipeline/matte_model.py" --verify)
[ "$r" = "ready: $O/models/rembg/isnet-anime.onnx (U2NET_HOME=$O/models/rembg)" ] || { echo "matte_model.py doesn't resolve the bundled model: $r"; exit 1; }
echo "isnet-anime.onnx: sha256 OK, resolved by matte_model.py"
# release binaries built from $FULL
install -Dm755 "$REL/lillith" "$O/bin/lillith"; install -Dm755 "$REL/lillith-settings" "$O/bin/lillith-settings"
install -Dm755 "$REL/examples/wizard" "$O/bin/lillith-setup-wizard"
strip --strip-unneeded "$O/bin/"*
# bundled llama-server (pinned b11829, official build, loopback only; no model)
BR=$W/bundle-root; rm -rf "$BR"; mkdir -p "$BR/tools" "$BR/bundle/llama"
cp -a "$WT/tools/bundle" "$BR/tools/"; cp "$WT/bundle/llama/llama.lock" "$BR/bundle/llama/"
bash "$BR/tools/bundle/make-bundle.sh" --fetch-only --cache "$P/tools/bundle-cache" --platforms linux-x64,linux-x64-vulkan | tail -n 3
for plat in linux-x64 linux-x64-vulkan; do
  [ -x "$BR/bundle/llama/$plat/llama-server" ] || { echo "no llama-server for $plat"; exit 1; }
  mkdir -p "$O/bundle/llama/$plat"; cp -a "$BR/bundle/llama/$plat/." "$O/bundle/llama/$plat/"
done
rm -rf "$BR"
# full offline voice kit: models + wheels, hardlinked from $VOICEKIT (/workspace/lillith/lillith-voice-kit) (streamed out of the published,
# SHA-256-checked 9e2446f package; the kit tarball itself is no longer on the box)
mkdir -p "$O/tools/lillith-voice"; for d in models wheels; do cp -a "$VOICEKIT/$d" "$O/tools/lillith-voice/$d"; done
( cd "$O/tools/lillith-voice/models" && sha256sum --quiet -c SHA256SUMS ) && echo "voice models: SHA256SUMS OK"
# launchers + per-user helpers (linux/aio) + /usr integration
install -Dm755 "$AIO/lillith-wrapper" "$O/launch/lillith"; ln "$O/launch/lillith" "$O/launch/lillith-settings"; ln "$O/launch/lillith" "$O/launch/lillith-setup-wizard"
install -Dm755 "$AIO/lillith-firstrun" "$O/launch/lillith-firstrun"; install -Dm755 "$AIO/lillith-uninstall" "$O/launch/lillith-uninstall"
install -Dm755 "$AIO/lillith-shadows.sh" "$O/launch/lillith-shadows.sh"
mkdir -p "$S/usr/bin"
for b in lillith lillith-settings lillith-setup-wizard lillith-firstrun lillith-uninstall; do ln -s "/opt/lillith/launch/$b" "$S/usr/bin/$b"; done
mkdir -p "$O/share/lillith"; ln -s ../../tools "$O/share/lillith/tools"     # video import finds tools/video-pipeline/user_import.py
mkdir -p "$S/usr/share/lillith"
ln -s /opt/lillith/assets/generated "$S/usr/share/lillith/generated"; ln -s /opt/lillith/assets/seasons.toml "$S/usr/share/lillith/seasons.toml"
install -Dm644 "$WT/linux/lillith.desktop" "$S/usr/share/applications/lillith.desktop"
grep -qx 'Exec=/usr/bin/lillith' "$S/usr/share/applications/lillith.desktop" && grep -qx 'Icon=lillith' "$S/usr/share/applications/lillith.desktop"
# every icon set for the picker; the shortcut icon ($SHORTCUT_ICON) as the hicolor `lillith`
while read -r id; do for s in 16 24 32 48 64 128 256; do install -Dm644 "$WT/branding/icons/$id/lillith-$s.png" "$S/usr/share/lillith/icons/$id/lillith-$s.png"; done; done < <(sed -n 's/^id = "\(.*\)"$/\1/p' "$WT/branding/icons.toml")
I="$WT/branding/icons/$SHORTCUT_ICON"; [ -f "$I/lillith-256.png" ] || { echo "no icon set $SHORTCUT_ICON"; exit 1; }
for s in 16 24 32 48 64 128 256; do install -Dm644 "$I/lillith-$s.png" "$S/usr/share/icons/hicolor/${s}x${s}/apps/lillith.png"; done
if [ -f "$I/icon-1024.png" ]; then
  install -Dm644 "$I/icon-1024.png" "$S/usr/share/icons/hicolor/1024x1024/apps/lillith.png"
  mkdir -p "$S/usr/share/icons/hicolor/512x512/apps"
  python3 -c 'import sys; from PIL import Image; Image.open(sys.argv[1]).convert("RGBA").resize((512,512), Image.LANCZOS).save(sys.argv[2], optimize=True)' "$I/icon-1024.png" "$S/usr/share/icons/hicolor/512x512/apps/lillith.png"
fi
install -Dm644 "$WT/kwin/lillith-bridge/metadata.json" "$S/usr/share/kwin/scripts/lillith-bridge/metadata.json"
install -Dm644 "$WT/kwin/lillith-bridge/contents/code/main.js" "$S/usr/share/kwin/scripts/lillith-bridge/contents/code/main.js"
# (b74) PR #16 QuantumSec: same as the repo's linux/PKGBUILD. User units + /usr/bin drop-ins, packaged only, never
# enabled (no symlinks in *.wants). `lillith quantumsec` is a subcommand of the main binary (crate lillith-quantumsec
# is a library linked into apps/lillith); the panel .desktop opens lillith-settings --tab quantumsec.
for u in lillith.service lillith-quantumsec.service; do
  install -Dm644 "$WT/linux/systemd/$u" "$S/usr/lib/systemd/user/$u"
  install -Dm644 "$WT/linux/systemd/package/$u.d/10-package-path.conf" "$S/usr/lib/systemd/user/$u.d/10-package-path.conf"
done
install -Dm644 "$WT/linux/lillith-quantumsec.desktop" "$S/usr/share/applications/lillith-quantumsec.desktop"
[ -z "$(find "$S/usr/lib/systemd" -name '*.wants' -o -type l)" ] || { echo "systemd: unexpected .wants/symlink (auto-enable)"; exit 1; }
install -Dm644 "$WT/LICENSE" "$S/usr/share/licenses/lillith-bin/LICENSE"; install -Dm644 "$WT/LICENSE-ASSETS.md" "$S/usr/share/licenses/lillith-bin/LICENSE-ASSETS.md"
mkdir -p "$S/usr/share/doc/lillith-bin"; CLIPS=$(grep -cE '^\[clips\.[^].]+\]$' "$O/assets/generated/manifest.toml"); sed "s/@@SHORT@@/$SHORT/g; s/@@CLIPS@@/$CLIPS/g" "$K/INSTALL-arch.md.in" > "$K/INSTALL-arch.md"; install -Dm644 "$K/INSTALL-arch.md" "$S/usr/share/doc/lillith-bin/INSTALL-arch.md"
find "$S" -type d -exec chmod 755 {} +
echo "clips in manifest: $(grep -cE '^\[clips\.[^].]+\]$' "$O/assets/generated/manifest.toml" || true)"
echo "shortcut icon: $SHORTCUT_ICON  ($(ls "$S/usr/share/icons/hicolor" | tr '\n' ' '))"
du -sh "$S"; df -h / | tail -1
