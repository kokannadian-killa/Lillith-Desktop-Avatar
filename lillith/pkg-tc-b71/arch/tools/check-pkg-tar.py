#!/usr/bin/env python3
"""Apply tools/check-release-zip.py's refusal rules to a pacman package (.pkg.tar.zst).

Usage: check-pkg-tar.py path/to/check-release-zip.py PKG.pkg.tar.zst
Every tar member goes through check-release-zip.why_refused() (same rules as the release
zips; .pem contents and nested *.zip are read from the stream, never extracted), plus:
any .onnx outside tools/lillith-voice/ must be Pose Builder's cut-out model with the size
and SHA-256 pinned in tools/video-pipeline/matte_model.py. Exit 0 clean, 1 refused, 2 bad input.
(Rebuilt 2026-10-30 for 22e047e: the earlier copy was lost with /workspace/lillith/scratch.)
"""
import hashlib, importlib.util, io, re, subprocess, sys, tarfile, zipfile
from pathlib import Path

crz_path, pkg = sys.argv[1], sys.argv[2]
spec = importlib.util.spec_from_file_location("crz", crz_path); crz = importlib.util.module_from_spec(spec); spec.loader.exec_module(crz)
mm = Path(crz_path).resolve().parent / "video-pipeline" / "matte_model.py"
src = mm.read_text()
PIN_SIZE = int(re.search(r"^MODEL_SIZE = (\d+)$", src, re.M).group(1))
PIN_SHA = re.search(r"^MODEL_SHA256 = '([0-9a-f]{64})'$", src, re.M).group(1)

class Info:  # the bits of zipfile.ZipInfo that why_refused() uses
    def __init__(self, name, isdir): self.filename = name + ("/" if isdir and not name.endswith("/") else ""); self._d = isdir
    def is_dir(self): return self._d

class OneFile:  # z.open(info) for why_refused(): the current member's bytes
    def __init__(self, data): self.data = data
    def open(self, info): return io.BytesIO(self.data)

refused = []; n = 0; models = []
p = subprocess.Popen(["zstd", "-dc", pkg], stdout=subprocess.PIPE)
with tarfile.open(fileobj=p.stdout, mode="r|") as t:
    for m in t:
        name = m.name
        if name.startswith(".") and "/" not in name:  # .PKGINFO .BUILDINFO .MTREE .INSTALL
            continue
        n += 1
        low = name.lower(); data = b""
        if m.isfile() and (low.endswith(".pem") or low.endswith(".zip")):
            data = t.extractfile(m).read()
        r = crz.why_refused(OneFile(data), Info(name, m.isdir()))
        if r:
            refused.append((name, r)); continue
        if m.isfile() and low.endswith(".zip"):
            try:
                with zipfile.ZipFile(io.BytesIO(data)) as z:
                    refused += list(crz.scan(z, name + crz.ARROW, 1))
            except Exception as e:
                refused.append((name, f"nested zip unreadable ({e})"))
        if m.isfile() and low.endswith(".onnx") and "/tools/lillith-voice/" not in "/" + name:
            h = hashlib.sha256(); f = t.extractfile(m)
            for b in iter(lambda: f.read(1 << 20), b""): h.update(b)
            if m.size == PIN_SIZE and h.hexdigest() == PIN_SHA and Path(name).name == "isnet-anime.onnx":
                models.append(name); print(f"cut-out model {name}: size + sha256 match matte_model.py")
            else:
                refused.append((name, f".onnx outside the voice kit that is not the pinned cut-out model ({m.size} bytes)"))
if p.wait() != 0:
    print("zstd failed"); sys.exit(2)
for name, r in refused: print(f"REFUSED {name}: {r}")
if not models: print("note: no cut-out model in the package")
print(f"checked {n} files, {len(refused)} refused")
sys.exit(1 if refused else 0)
