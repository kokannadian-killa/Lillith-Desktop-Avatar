"""voice_choices(): clone_ready sees embeddings wherever playback finds them
(embedding_dirs), e.g. <voice home>/lib/voices of an installed kit."""
import os, sys, tempfile

tmp = tempfile.mkdtemp(prefix="lillith-vc-")
os.environ["LILLITH_VOICE_HOME"] = os.path.join(tmp, "home")
os.environ["LILLITH_POCKET_DIR"] = os.path.join(tmp, "pocket")
lib = os.path.join(tmp, "home", "lib", "voices")
os.makedirs(lib)
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from lillith_voice import core  # noqa: E402

core.pocket_available = lambda model_dir=None: True
# Only the installed lib/voices counts here (the source kit ships its own voices/).
core.embedding_dirs = lambda: [lib]
core.encoder_available = lambda: False
for key in core.VOICE_CHOICES:
    p = core.PRESETS[key]
    open(os.path.join(lib, (p.voice or key) + ".npy"), "wb").write(b"\0" * 16)
vc = {c["key"]: c for c in core.voice_choices()}
bad = [k for k, c in vc.items() if not c["clone_ready"]]
print("installed in lib/voices:", "OK" if not bad else "NOT READY: " + ", ".join(bad))
for f in os.listdir(lib):
    os.remove(os.path.join(lib, f))
bad2 = [c["key"] for c in core.voice_choices() if c["clone_ready"]]
print("no embeddings anywhere:", "OK" if not bad2 else "READY WITHOUT EMBEDDING: " + ", ".join(bad2))
sys.exit(1 if bad or bad2 else 0)
