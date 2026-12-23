#!/bin/bash
# Refresh win stage (batch76) (installed test-build-857d55e-setup: python, ffmpeg, llama b11829, voice aac7fecd1f18, rembg)
# to main $FULL: exes, art (hardlinks into the clean worktree), seasons, icons, Pose Builder tools, docs.
set -euo pipefail
L=/workspace/lillith; S=/var/tmp/lillith-b75/win/stage; T=${TREE:-$L/wt-gate75}; FULL=${FULL:?}; BIN=${BIN:-$L/b76-winbin}
[ "$(git -C $T rev-parse HEAD)" = $FULL ] && [ -z "$(git -C $T status --porcelain --untracked-files=no)" ] || { echo "tree not clean at $FULL"; exit 1; }
A=$S/app
cp -p $BIN/lillith.exe $BIN/lillith-settings.exe $BIN/lillith-admin.exe $A/
rm -rf $A/assets/generated; (cd $T && git ls-files -z assets/generated | xargs -0 -I{} sh -c 'mkdir -p "$(dirname "$1/$2")" && cp -p "$2" "$1/$2"' _ $A {}); cp $T/assets/seasons.toml $A/assets/seasons.toml
python3 - $T $A <<'PY'
import sys, tomllib, pathlib
t, a = map(pathlib.Path, sys.argv[1:3])
def pages(n):
    if isinstance(n, dict):
        for k, v in n.items():
            if k == "page" and isinstance(v, str) and v: yield v
            else: yield from pages(v)
    elif isinstance(n, list):
        for v in n: yield from pages(v)
m = tomllib.loads((a/"assets/generated/manifest.toml").read_text())
miss = [p for p in set(pages(m)) if not (a/"assets/generated"/p).is_file()]
lfs = [str(p) for p in (a/"assets/generated").rglob("*") if p.is_file() and p.stat().st_size < 200 and p.read_bytes().startswith(b"version https://git-lfs")]
print("clips", len(m["clips"]), "pages", len(set(pages(m))), "missing", len(miss), "lfs_pointers", len(lfs))
sys.exit(1 if miss or lfs else 0)
PY
cp $T/windows/lillith.ico $A/lillith.ico
rm -rf $A/icons; python3 - $T/branding $A/icons <<'PY'
import shutil, sys, tomllib
from pathlib import Path
b, out = Path(sys.argv[1]), Path(sys.argv[2])
reg = tomllib.loads((b/"icons.toml").read_text()); out.mkdir(parents=True)
for i in reg["icon"]:
    shutil.copy(b/i["ico"], out/f'{i["id"]}.ico')
    d = out/i["id"]; d.mkdir(exist_ok=True)
    for s in (64, 128): shutil.copy(b/i["png"].replace("{size}", str(s)), d/f"lillith-{s}.png")
print("icons", len(reg["icon"]), "default", reg["default"])
PY
rm -rf $A/tools/video-pipeline $A/tools/matte-clean
(cd $T && git ls-files -z tools/video-pipeline tools/matte-clean | grep -zv '^tools/video-pipeline/tests/' | xargs -0 -I{} install -D -m644 {} $A/{})
python3 - $T $A <<'PY'
import hashlib,sys,pathlib
t,a=map(pathlib.Path,sys.argv[1:3])
h=hashlib.sha256((a/'models/rembg/isnet-anime.onnx').read_bytes()).hexdigest()
ok=h in (t/'tools/video-pipeline/matte_model.py').read_text(); print('rembg sha', h[:16], 'pinned' if ok else 'NOT PINNED'); sys.exit(0 if ok else 1)
PY
rm -rf $A/docs; mkdir -p $A/docs; cp $T/LICENSE $T/LICENSE-ASSETS.md $A/docs/
grep -q "$(awk '$1=="asset"&&$2=="windows-x64"{print $3}' $T/bundle/llama/llama.lock)" $A/bundle/llama/windows-x64/BUNDLE.txt && echo "llama windows-x64 = lock pin"
[[ -f $S/voice/python/pythonw.exe && -f $S/voice/models/pocket/voices/lillith.npy ]] || { echo "voice layout bad"; exit 1; }
(cd $S/voice && sha256sum -c --quiet --ignore-missing SHA256SUMS) && echo "voice SHA256SUMS OK (present files)"
env -u VOICE_ALLOW_STALE $T/tools/lillith-voice/windows/check-payload-fresh.sh $S
for f in micgate.py launchguard.py; do [ -f $S/voice/lib/lillith_voice/$f ] && echo "voice has $f"; done
echo "STAGE_DONE $(du -sh $S | cut -f1)"
