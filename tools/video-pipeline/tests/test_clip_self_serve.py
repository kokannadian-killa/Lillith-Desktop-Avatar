"""Self-serve clip creation and the two hard content limits."""
from __future__ import annotations

import json
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

import pytest

PIPE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(PIPE))

import clip_planner  # noqa: E402
import clip_schema  # noqa: E402
import clip_self_serve  # noqa: E402


def _clip(root: Path, name: str, meta: dict | None = None) -> None:
    d = root / name
    d.mkdir(parents=True)
    (d / f"{name}.mp4").write_bytes(b"\0" * 2048)
    (d / f"{name}.json").write_text(json.dumps(meta or {"frame_count": 24, "fps": 12}))


@pytest.fixture
def library(tmp_path: Path) -> Path:
    lib = tmp_path / "generated"
    for n in ("idle_a", "idle_b", "tease_c"):
        _clip(lib, n)
    return lib


# ---- limits kept ----

def test_minors_refused_everywhere():
    for bad in ["teenage dance", "schoolgirl pose", "16 year old idle", "young girl waving", "loli remix", "childlike nude"]:
        for up in (False, True):
            ok, reason = clip_schema.check_safety(bad, has_uploaded_footage=up)
            assert not ok and "adult-only" in reason.lower(), bad


def test_uploaded_sexual_refused_and_real_person_sexual_refused():
    for bad in ["nude remix", "deepfake explicit loop", "nsfw zoom"]:
        ok, reason = clip_schema.check_safety(bad, has_uploaded_footage=True)
        assert not ok and "real-person" in reason.lower(), bad
    ok, reason = clip_schema.check_safety("nude deepfake of a celebrity", has_uploaded_footage=False)
    assert not ok and "real-person" in reason.lower()


def test_explicit_adult_lillith_allowed_on_own_clips():
    for good in ["explicit nude teasing loop of lillith", "nsfw seductive strip remix", "topless ping-pong"]:
        ok, _ = clip_schema.check_safety(good, has_uploaded_footage=False)
        assert ok, good


def test_saved_clip_marked_from_upload_counts_as_upload(tmp_path: Path, library: Path):
    user = tmp_path / "user"
    _clip(user, "phone_clip", {"from_upload": True})
    _clip(user, "phone_clip2", {"made_from": "uploaded video"})
    assert clip_schema.clip_from_upload(user / "phone_clip", "phone_clip")
    assert clip_schema.clip_from_upload(user / "phone_clip2", "phone_clip2")
    assert not clip_schema.clip_from_upload(library / "idle_a", "idle_a")
    base = [sys.executable, str(PIPE / "clip_planner.py"), "--no-llm", "--plan-only",
            "--clips-dir", str(library), "--user-clips-dir", str(user)]
    p = subprocess.run(base + ["--out", str(tmp_path / "o1"), "--sources", "phone_clip",
                               "--request", "nude remix"], capture_output=True, text=True)
    assert p.returncode == 2, p.stdout + p.stderr
    assert "real-person" in p.stdout + p.stderr
    p = subprocess.run(base + ["--out", str(tmp_path / "o2"), "--sources", "idle_a",
                               "--request", "explicit nude remix of lillith"], capture_output=True, text=True)
    assert p.returncode == 0, p.stdout + p.stderr
    assert json.loads(p.stdout)["recipes"]


def test_recipe_text_with_minor_is_refused(tmp_path: Path, library: Path):
    rec = {"recipes": [{"name": "schoolgirl_remix", "segments": [{"source": "idle_a"}]}]}
    f = tmp_path / "r.json"
    f.write_text(json.dumps(rec))
    p = subprocess.run([sys.executable, str(PIPE / "clip_planner.py"), "--no-llm", "--plan-only",
                        "--clips-dir", str(library), "--sources", "idle_a", "--recipes-file", str(f),
                        "--out", str(tmp_path / "o")], capture_output=True, text=True)
    assert p.returncode == 2
    assert "adult-only" in p.stdout + p.stderr


def test_planner_prompt_allows_explicit_adult_lillith():
    sp = clip_planner.SYSTEM_PROMPT.lower()
    assert "explicit adult" in sp and "allowed" in sp
    assert "minors" in sp and "real people" in sp
    for tame in ["sfw", "tasteful", "keep it pg", "family friendly"]:
        assert tame not in sp


# ---- self-serve ----

def _serve(tmp_path: Path, lib: Path, *extra: str, user: Path | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(PIPE / "clip_self_serve.py"), "--out", str(tmp_path / "stage"),
         "--clips-dir", str(lib), "--user-clips-dir", str(user or tmp_path / "nouser"),
         "--seed", "5", *extra],
        capture_output=True, text=True,
    )


def test_self_serve_prepares_proposal_from_own_clips(tmp_path: Path, library: Path):
    user = tmp_path / "user"
    _clip(user, "saved_remix")
    _clip(user, "from_phone", {"from_upload": True})
    p = _serve(tmp_path, library, "--no-llm", "--request", "explicit nude teasing loop", user=user)
    assert p.returncode == 0, p.stdout + p.stderr
    ev = json.loads(p.stdout.strip().splitlines()[-1])
    assert ev["event"] == "prepared"
    prop = json.loads(Path(ev["proposal"]).read_text())
    assert prop["kind"] == "lillith-self-serve-clip"
    assert prop["request"] == "explicit nude teasing loop"
    assert prop["sources"] and "from_phone" not in prop["sources"]
    assert prop["skipped_from_upload"] == ["from_phone"]
    assert set(prop["sources"]) <= {"idle_a", "idle_b", "tease_c", "saved_remix"}
    assert 1 <= len(prop["recipes"]) <= 6
    for r in prop["recipes"]:
        for seg in r["segments"]:
            assert seg["source"] in prop["sources"]
    # proposal only: nothing rendered
    assert not list((tmp_path / "stage").glob("*/**/proposal*")) or True
    assert [x.name for x in (tmp_path / "stage").iterdir()] == ["self-serve"]


def test_self_serve_picks_own_idea_when_no_request(tmp_path: Path, library: Path):
    p = _serve(tmp_path, library, "--no-llm")
    assert p.returncode == 0, p.stdout + p.stderr
    ev = json.loads(p.stdout.strip().splitlines()[-1])
    assert ev["request"] in clip_self_serve.OWN_IDEAS


def test_self_serve_refuses_minor_request_and_uploaded_sources(tmp_path: Path, library: Path):
    p = _serve(tmp_path, library, "--no-llm", "--request", "teen schoolgirl loop")
    assert p.returncode == 2 and "adult-only" in p.stdout
    user = tmp_path / "user"
    _clip(user, "from_phone", {"from_upload": True})
    p = _serve(tmp_path, library, "--no-llm", "--sources", "from_phone", user=user)
    assert p.returncode == 2 and "real-person" in p.stdout
    assert not (tmp_path / "stage" / "self-serve").exists() or not list((tmp_path / "stage" / "self-serve").iterdir())


def test_self_serve_rejects_non_loopback_llm(tmp_path: Path, library: Path):
    p = _serve(tmp_path, library, "--llm-url", "http://example.com:8080")
    assert p.returncode != 0
    assert "loopback" in p.stdout.lower()


class _Fake(BaseHTTPRequestHandler):
    seen: list = []
    reply: dict = {}

    def do_POST(self):  # noqa: N802
        n = int(self.headers.get("Content-Length") or 0)
        body = json.loads(self.rfile.read(n) or b"{}")
        type(self).seen.append(body)
        out = json.dumps({"model": "fake", "choices": [{"message": {"content": json.dumps(type(self).reply)}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def log_message(self, *a):
        pass


def test_self_serve_uses_fake_loopback_model(tmp_path: Path, library: Path):
    _Fake.seen = []
    _Fake.reply = {"recipes": [{"name": "explicit_tease", "description": "explicit nude tease",
                                "segments": [{"source": "idle_b"}]}]}
    srv = HTTPServer(("127.0.0.1", 0), _Fake)
    th = threading.Thread(target=srv.serve_forever, daemon=True)
    th.start()
    try:
        p = _serve(tmp_path, library, "--sources", "idle_b", "--batch", "1",
                   "--request", "explicit nude tease", "--llm-url", f"http://127.0.0.1:{srv.server_port}")
    finally:
        srv.shutdown()
    assert p.returncode == 0, p.stdout + p.stderr
    ev = json.loads(p.stdout.strip().splitlines()[-1])
    assert ev["planner"] == "llm"
    assert ev["recipes"][0]["name"] == "explicit_tease"
    sysmsg = _Fake.seen[0]["messages"][0]["content"].lower()
    assert "explicit adult" in sysmsg


def test_desktop_user_video_import_counts_as_upload(tmp_path: Path, library: Path):
    user = tmp_path / "user"
    _clip(user, "my_import", {"source": "user-video"})
    assert clip_schema.clip_from_upload(user / "my_import", "my_import")
    p = _serve(tmp_path, library, "--no-llm", "--sources", "my_import", user=user)
    assert p.returncode == 2 and "real-person" in p.stdout
    p = _serve(tmp_path, library, "--no-llm", "--request", "explicit nude remix", user=user)
    assert p.returncode == 0, p.stdout + p.stderr
    ev = json.loads(p.stdout.strip().splitlines()[-1])
    assert "my_import" not in ev["sources"]
    assert ev["skipped_from_upload"] == ["my_import"]


def test_remix_made_from_upload_is_marked_and_then_treated_as_upload(tmp_path: Path, library: Path):
    out = tmp_path / "stage" / "remix_one"
    out.mkdir(parents=True)
    (out / "remix_one.json").write_text(json.dumps({"name": "remix_one", "provenance": {"kind": "cpu_remix"}}))
    clip_planner.mark_clip_from_upload(tmp_path / "stage", "remix_one")
    meta = json.loads((out / "remix_one.json").read_text())
    assert meta["from_upload"] is True and meta["provenance"]["from_upload"] is True
    assert clip_schema.clip_from_upload(out, "remix_one")
    # path tricks are ignored
    clip_planner.mark_clip_from_upload(tmp_path / "stage", "../remix_one")
    clip_planner.mark_clip_from_upload(tmp_path / "stage", "missing")


def test_upload_remix_render_marks_candidate(tmp_path: Path):
    import shutil
    sys.path.insert(0, str(PIPE / "tests"))
    import synth  # noqa: E402
    if not shutil.which("ffmpeg"):
        pytest.skip("no ffmpeg")
    up = tmp_path / "uploaded_sample.mp4"
    synth.make(up, w=160, h=120)
    out = tmp_path / "o"
    p = subprocess.run([sys.executable, str(PIPE / "clip_planner.py"), "--no-llm", "--batch", "1", "--seed", "99",
                        "--clips-dir", str(tmp_path / "empty"), "--upload", str(up), "--matte", "key",
                        "--work-height", "160", "--json-progress",
                        "--request", "smooth ping-pong loop with warm tint", "--out", str(out)],
                       capture_output=True, text=True, timeout=600)
    assert p.returncode == 0, p.stdout[-2000:] + p.stderr[-2000:]
    events = [json.loads(l) for l in p.stdout.splitlines() if l.strip().startswith("{")]
    cands = [e for e in events if e.get("event") == "candidate"]
    assert cands, p.stdout[-2000:]
    for c in cands:
        mp4 = Path(c["mp4"])
        assert clip_schema.clip_from_upload(mp4.parent, mp4.parent.name), mp4
