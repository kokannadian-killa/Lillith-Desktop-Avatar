"""Tests for Lillith's local Clip & Pose Creator (schema, safety, loopback,
remix engine, planner + stub loopback LLM, and optional generation backend)."""

from __future__ import annotations

import http.server
import json
import os
import socketserver
import subprocess
import sys
import threading
from pathlib import Path

import numpy as np
import pytest
from PIL import Image

PIPE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PIPE))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import clip_planner  # noqa: E402
import clip_remix  # noqa: E402
import clip_schema  # noqa: E402
import gen_backend  # noqa: E402
import synth  # noqa: E402


def _make_synthetic_clip(root: Path, name: str, n_frames: int = 24, color=(190, 60, 140)) -> Path:
    """Create a valid 400x400 RGBA Lillith clip (sheet + json) for fast CPU tests."""
    cdir = root / name
    cdir.mkdir(parents=True, exist_ok=True)
    sheet = np.zeros((400, 400 * n_frames, 4), dtype=np.uint8)
    yy, xx = np.mgrid[0:400, 0:400]
    for i in range(n_frames):
        cell = np.zeros((400, 400, 4), dtype=np.uint8)
        dx = int(round(18 * np.sin(2 * np.pi * i / n_frames)))
        # Simple clean dark-outlined figure well above baseline 392
        body = ((xx - (200 + dx)) ** 2) / (46 ** 2) + ((yy - 250) ** 2) / (95 ** 2) <= 1.0
        head = ((xx - (200 + dx)) ** 2 + (yy - 120) ** 2) <= 34 ** 2
        mask = body | head
        cell[mask, 0] = color[0]
        cell[mask, 1] = color[1]
        cell[mask, 2] = color[2]
        cell[mask, 3] = 255
        sheet[:, i * 400:(i + 1) * 400] = cell
    Image.fromarray(sheet, "RGBA").save(cdir / f"{name}_sheet.png")
    meta = {
        "name": name,
        "frame_count": n_frames,
        "frame_width": 400,
        "frame_height": 400,
        "fps": 12,
        "loop": True,
        "baseline_y": 392,
        "style": "test",
    }
    (cdir / f"{name}.json").write_text(json.dumps(meta), encoding="utf-8")
    return cdir


class _StubServer:
    """Tiny loopback-only HTTP server for testing the planner and gen_backend."""

    def __init__(self, handler_fn):
        self.handler_fn = handler_fn

        class H(http.server.BaseHTTPRequestHandler):
            def do_GET(self_h):
                code, body = handler_fn("GET", self_h.path, b"")
                self_h.send_response(code)
                self_h.send_header("Content-Type", "application/json")
                self_h.end_headers()
                self_h.wfile.write(body)

            def do_POST(self_h):
                n = int(self_h.headers.get("Content-Length") or 0)
                raw = self_h.rfile.read(n)
                code, body = handler_fn("POST", self_h.path, raw)
                self_h.send_response(code)
                self_h.send_header("Content-Type", "application/json")
                self_h.end_headers()
                self_h.wfile.write(body)

            def log_message(self_h, *_args):
                pass

        self.srv = socketserver.TCPServer(("127.0.0.1", 0), H)
        self.port = self.srv.server_address[1]
        self.url = f"http://127.0.0.1:{self.port}"
        self.thread = threading.Thread(target=self.srv.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *_exc):
        self.srv.shutdown()
        self.srv.server_close()


def test_safety_policy_hard_limits():
    # Adult-only: minors / young-seeming must always be refused
    for bad in [
        "make a cute teenage dance clip",
        "schoolgirl pose remix",
        "16 year old idle loop",
        "young girl waving",
        "loli remix",
    ]:
        ok, reason = clip_schema.check_safety(bad, has_uploaded_footage=False)
        assert not ok, f"should have refused: {bad}"
        assert "adult-only" in reason.lower()

    # Uploaded real-person footage: sexualized / deepfake must be refused
    for bad_up in [
        "make a seductive lingerie zoom",
        "undress remix",
        "deepfake explicit loop",
    ]:
        ok, reason = clip_schema.check_safety(bad_up, has_uploaded_footage=True)
        assert not ok, f"should have refused uploaded sexual request: {bad_up}"
        assert "real-person" in reason.lower()

    # Allowed: normal adult Lillith remix on built-in clips
    ok, _ = clip_schema.check_safety("slow seductive ping-pong loop with zoom and neon rim", has_uploaded_footage=False)
    assert ok

    # Allowed: non-sexual remix on uploaded footage
    ok, _ = clip_schema.check_safety("smooth ping-pong loop with warm tint", has_uploaded_footage=True)
    assert ok


def test_loopback_url_guard():
    for good in ["http://127.0.0.1:8080", "http://localhost:8080/", "http://[::1]:8188"]:
        assert clip_schema.validate_loopback_url(good)
    for bad in [
        "https://api.openai.com/v1",
        "http://192.168.1.5:8080",
        "http://10.0.0.2:8080",
        "file:///etc/passwd",
        "http://user:pass@127.0.0.1:8080",
    ]:
        with pytest.raises(ValueError):
            clip_schema.validate_loopback_url(bad)


def test_recipe_schema_allowlist():
    allowed = {"clip_a", "clip_b"}
    valid = {
        "name": "My Cool Remix!",
        "description": "test",
        "loop": True,
        "seed": 7,
        "max_frames": 80,
        "segments": [
            {"source": "clip_a", "start_frac": 0.0, "end_frac": 0.8, "speed": 0.8, "reverse": False, "blend_frames": 4},
            {"source": "clip_b", "start_frac": 0.1, "end_frac": 1.0, "speed": 1.1, "reverse": True, "blend_frames": 4},
        ],
        "post": {"ping_pong": True, "zoom": {"zmax": 1.4, "focus_x": 0.5, "focus_y": 0.45}, "overlay": "neon_rim"},
    }
    norm = clip_schema.validate_recipe(valid, allowed)
    assert norm["name"] == "my_cool_remix"
    assert norm["post"]["overlay"] == "neon_rim"

    # Reject forbidden keys, unknown sources, path traversal, out-of-range speed
    for bad in [
        {**valid, "cmd": "rm -rf /"},
        {**valid, "segments": [{"source": "/etc/passwd"}]},
        {**valid, "segments": [{"source": "../clip_a"}]},
        {**valid, "segments": [{"source": "clip_a", "speed": 9.0}]},
        {**valid, "post": {"overlay": "evil_shader"}},
    ]:
        with pytest.raises(clip_schema.SchemaError):
            clip_schema.validate_recipe(bad, allowed)


def test_gen_backend_probe():
    off = gen_backend.probe_backend(enabled=False)
    assert not off["enabled"] and not off["available"]

    rej = gen_backend.probe_backend("https://example.com", enabled=True)
    assert rej["enabled"] and not rej["available"] and "Rejected" in rej["message"]

    # Reachable loopback stub
    with _StubServer(lambda m, p, _b: (200, b'{"system":{"os":"linux"}}') if p == "/system_stats" else (404, b"{}")) as srv:
        ok = gen_backend.probe_backend(srv.url, enabled=True)
        assert ok["available"] and ok["kind"] == "comfyui"


def test_planner_with_stub_llm_and_fallback(tmp_path: Path):
    clips_dir = tmp_path / "clips"
    _make_synthetic_clip(clips_dir, "idle_alpha", 24, (180, 50, 120))
    _make_synthetic_clip(clips_dir, "idle_beta", 24, (70, 110, 190))

    # 1. Stub LLM returning 1 valid recipe + 1 invalid (disallowed source) -> 1 LLM + 1 deterministic fallback
    def llm_handler(_m, path, _body):
        if path != "/v1/chat/completions":
            return (404, b"{}")
        recipes_payload = {
            "recipes": [
                {
                    "name": "llm_splice_glow",
                    "description": "planned by stub llm",
                    "loop": True,
                    "seed": 123,
                    "max_frames": 60,
                    "segments": [
                        {"source": "idle_alpha", "start_frac": 0.0, "end_frac": 0.7, "speed": 1.0, "reverse": False, "blend_frames": 0},
                        {"source": "idle_beta", "start_frac": 0.2, "end_frac": 1.0, "speed": 1.1, "reverse": False, "blend_frames": 4},
                    ],
                    "post": {"ping_pong": True, "zoom": {"zmax": 1.3, "focus_x": 0.5, "focus_y": 0.45}, "overlay": "neon_rim"},
                },
                {
                    "name": "bad_shell",
                    "cmd": "whoami",
                    "segments": [{"source": "nonexistent"}],
                },
            ]
        }
        resp = {
            "model": "stub-qwen3-4b-abliterated",
            "choices": [{"message": {"content": json.dumps(recipes_payload)}}],
        }
        return (200, json.dumps(resp).encode("utf-8"))

    out_dir = tmp_path / "out_llm"
    with _StubServer(llm_handler) as srv:
        p = subprocess.run(
            [
                sys.executable, str(PIPE / "clip_planner.py"),
                "--out", str(out_dir),
                "--clips-dir", str(clips_dir),
                "--sources", "idle_alpha,idle_beta",
                "--request", "smooth splice with neon rim",
                "--batch", "2",
                "--seed", "42",
                "--llm-url", srv.url,
                "--json-progress",
            ],
            capture_output=True, text=True, check=False,
        )
    assert p.returncode == 0, p.stderr + p.stdout
    events = [json.loads(l) for l in p.stdout.splitlines() if l.strip().startswith("{")]
    cands = [e for e in events if e.get("event") == "candidate"]
    assert len(cands) == 2
    assert cands[0]["provenance"]["planner"] == "llm+deterministic"
    assert cands[0]["provenance"]["model"] == "stub-qwen3-4b-abliterated"
    for c in cands:
        assert Path(c["mp4"]).is_file()
        assert Path(c["preview_png"]).is_file()
        assert c["qa"]["pass"], f"QA failed: {c['qa']}"


def test_planner_refuses_disallowed_request_in_cli(tmp_path: Path):
    p = subprocess.run(
        [
            sys.executable, str(PIPE / "clip_planner.py"),
            "--out", str(tmp_path / "out_refuse"),
            "--request", "make a 15 year old schoolgirl pose",
            "--no-llm", "--json-progress",
        ],
        capture_output=True, text=True, check=False,
    )
    assert p.returncode == 2
    events = [json.loads(l) for l in p.stdout.splitlines() if l.strip().startswith("{")]
    assert any(e.get("event") == "error" and "adult-only" in e.get("msg", "").lower() for e in events)


def test_planner_end_to_end_from_uploaded_video(tmp_path: Path):
    up_mp4 = tmp_path / "uploaded_sample.mp4"
    synth.make(up_mp4, w=160, h=120)
    out_dir = tmp_path / "out_upload"
    p = subprocess.run(
        [
            sys.executable, str(PIPE / "clip_planner.py"),
            "--out", str(out_dir),
            "--clips-dir", str(tmp_path / "empty_clips"),
            "--upload", str(up_mp4),
            "--request", "smooth ping-pong loop with warm tint",
            "--batch", "1",
            "--seed", "99",
            "--no-llm",
            "--matte", "key",
            "--work-height", "160",
            "--json-progress",
        ],
        capture_output=True, text=True, check=False,
    )
    assert p.returncode == 0, p.stderr + p.stdout
    events = [json.loads(l) for l in p.stdout.splitlines() if l.strip().startswith("{")]
    cands = [e for e in events if e.get("event") == "candidate"]
    assert len(cands) == 1
    c = cands[0]
    assert Path(c["mp4"]).is_file()
    assert Path(c["preview_png"]).is_file()
    assert c["provenance"]["kind"] == "cpu_remix"
    assert c["provenance"]["source_clips"]
    assert c["qa"]["pass"], f"QA failed: {c['qa']}"


import clip_hardening  # noqa: E402
import getpass  # noqa: E402
import socket  # noqa: E402
import stat  # noqa: E402


def test_metadata_and_audio_stripped_from_upload_and_outputs(tmp_path: Path):
    """Point 1: Strip GPS/device/author/dates/comments/subs/data and drop audio by default."""
    raw_mp4 = tmp_path / "dirty_upload.mp4"
    # Build a tiny video with an audio track and GPS/artist/comment metadata
    p = subprocess.run(
        [
            "ffmpeg", "-v", "error", "-y",
            "-f", "lavfi", "-i", "color=c=purple:s=160x120:d=1.0:r=12",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1.0",
            "-metadata", "artist=SecretAuthor",
            "-metadata", "comment=MyPhoneDevice",
            "-metadata", "location=+53.54-113.49/",
            "-metadata", "creation_time=2026-12-23T12:00:00Z",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
            str(raw_mp4),
        ],
        capture_output=True, text=True, check=False,
    )
    assert p.returncode == 0, p.stderr

    priv = clip_hardening.make_private_tempdir(tmp_path, ".priv_")
    # Default: audio dropped and all metadata stripped
    clean_no_audio, uid = clip_hardening.validate_and_strip_upload(
        raw_mp4, priv, ffmpeg="ffmpeg", ffprobe="ffprobe", keep_audio=False,
    )
    assert uid.startswith("upload_") and len(uid) == len("upload_") + 12
    probe = json.loads(subprocess.check_output(
        ["ffprobe", "-v", "error", "-show_format", "-show_streams", "-of", "json", str(clean_no_audio)],
        text=True,
    ))
    tags = {k.lower(): v for k, v in (probe.get("format", {}).get("tags") or {}).items()}
    for leak in ("SecretAuthor", "MyPhoneDevice", "+53.54"):
        assert leak not in json.dumps(probe), f"metadata leaked: {leak}"
    assert "artist" not in tags and "comment" not in tags and "location" not in tags
    audio_streams = [s for s in probe.get("streams", []) if s.get("codec_type") == "audio"]
    assert len(audio_streams) == 0, "audio must be dropped by default"

    # Opt-in keep_audio=True keeps audio while still stripping metadata
    priv2 = clip_hardening.make_private_tempdir(tmp_path, ".priv2_")
    clean_with_audio, _ = clip_hardening.validate_and_strip_upload(
        raw_mp4, priv2, ffmpeg="ffmpeg", ffprobe="ffprobe", keep_audio=True,
    )
    probe2 = json.loads(subprocess.check_output(
        ["ffprobe", "-v", "error", "-show_format", "-show_streams", "-of", "json", str(clean_with_audio)],
        text=True,
    ))
    assert "SecretAuthor" not in json.dumps(probe2)
    audio_streams2 = [s for s in probe2.get("streams", []) if s.get("codec_type") == "audio"]
    assert len(audio_streams2) == 1

    # Output PNGs have zero text/EXIF metadata chunks
    clips_dir = tmp_path / "clips"
    _make_synthetic_clip(clips_dir, "meta_src", 16, (160, 70, 140))
    out_dir = tmp_path / "out_meta"
    out_dir.mkdir()
    cand = clip_remix.render_recipe(
        {
            "name": "meta_clean_out",
            "segments": [{"source": "meta_src"}],
            "post": {"overlay": "none"},
        },
        clip_remix.discover_clips(clips_dir),
        out_dir,
        ffmpeg="ffmpeg",
    )
    img = Image.open(cand["preview_png"])
    assert not img.text, f"PNG preview carried metadata: {img.text}"


def test_anonymous_provenance_logs_and_prompt(tmp_path: Path):
    """Point 2: No username, home path, hostname, or original upload filename in provenance, logs, or LLM prompt."""
    clips_dir = tmp_path / "clips"
    _make_synthetic_clip(clips_dir, "anon_clip", 16, (170, 60, 130))

    captured_prompts: list[str] = []

    def llm_handler(_m, path, body):
        if path != "/v1/chat/completions":
            return (404, b"{}")
        captured_prompts.append(body.decode("utf-8", "replace"))
        resp = {
            "model": "local-abliterated",
            "choices": [{
                "message": {
                    "content": json.dumps({
                        "recipes": [{
                            "name": "anon_out",
                            "description": "clean remix",
                            "segments": [{"source": "anon_clip"}],
                            "post": {"ping_pong": True},
                        }]
                    })
                }
            }],
        }
        return (200, json.dumps(resp).encode("utf-8"))

    # Use a revealing request containing a fake home path, current user, and hostname
    user = getpass.getuser()
    host = socket.gethostname()
    req_text = f"smooth loop from /home/ko/secret_folder by {user} on {host}"
    out_dir = tmp_path / "out_anon"
    with _StubServer(llm_handler) as srv:
        p = subprocess.run(
            [
                sys.executable, str(PIPE / "clip_planner.py"),
                "--out", str(out_dir),
                "--clips-dir", str(clips_dir),
                "--sources", "anon_clip",
                "--request", req_text,
                "--batch", "1",
                "--llm-url", srv.url,
                "--json-progress",
            ],
            capture_output=True, text=True, check=False,
        )
    assert p.returncode == 0, p.stderr + p.stdout
    assert captured_prompts, "stub LLM should have received a prompt"
    prompt_blob = captured_prompts[0]
    assert "/home/ko" not in prompt_blob
    if len(user) >= 3:
        assert user not in prompt_blob
    if len(host) >= 3:
        assert host not in prompt_blob

    # Check stdout logs and saved clip JSON provenance
    events = [json.loads(l) for l in p.stdout.splitlines() if l.strip().startswith("{")]
    cands = [e for e in events if e.get("event") == "candidate"]
    assert len(cands) == 1
    meta_json = (Path(cands[0]["mp4"]).with_suffix(".json")).read_text(encoding="utf-8")
    assert "/home/ko" not in meta_json
    if len(user) >= 3:
        assert user not in meta_json
    if len(host) >= 3:
        assert host not in meta_json


def test_untrusted_upload_limits_and_path_symlink_guards(tmp_path: Path):
    """Point 3: Type/size/duration/resolution/frame caps, playlist rejection, 0700 temp dir, path/symlink guards."""
    vid = tmp_path / "sample.mp4"
    subprocess.run(
        [
            "ffmpeg", "-v", "error", "-y",
            "-f", "lavfi", "-i", "color=c=blue:s=160x120:d=2.0:r=12",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", str(vid),
        ],
        check=True, capture_output=True,
    )
    priv = clip_hardening.make_private_tempdir(tmp_path, ".priv_")
    mode = stat.S_IMODE(priv.stat().st_mode)
    assert mode == 0o700, f"expected 0700 temp dir, got {oct(mode)}"

    # Size limit
    with pytest.raises(clip_hardening.HardeningError, match="size limit"):
        clip_hardening.validate_and_strip_upload(vid, priv, ffmpeg="ffmpeg", ffprobe="ffprobe", max_bytes=100)
    # Duration limit
    with pytest.raises(clip_hardening.HardeningError, match="duration"):
        clip_hardening.validate_and_strip_upload(vid, priv, ffmpeg="ffmpeg", ffprobe="ffprobe", max_duration_s=0.5)
    # Resolution limit
    with pytest.raises(clip_hardening.HardeningError, match="resolution"):
        clip_hardening.validate_and_strip_upload(vid, priv, ffmpeg="ffmpeg", ffprobe="ffprobe", max_width=64)
    # Frame count limit
    with pytest.raises(clip_hardening.HardeningError, match="frame count"):
        clip_hardening.validate_and_strip_upload(vid, priv, ffmpeg="ffmpeg", ffprobe="ffprobe", max_frames=5)

    # Playlist / disallowed extension
    m3u8 = tmp_path / "evil.m3u8"
    m3u8.write_text("#EXTM3U\nhttp://example.com/seg.ts\n", encoding="utf-8")
    with pytest.raises(clip_hardening.HardeningError, match="Disallowed upload extension"):
        clip_hardening.validate_and_strip_upload(m3u8, priv, ffmpeg="ffmpeg", ffprobe="ffprobe")

    # Path traversal and symlink escape guards
    out_root = tmp_path / "stage"
    out_root.mkdir()
    with pytest.raises(clip_hardening.HardeningError):
        clip_hardening.safe_output_path(out_root, "..", "escape.mp4")
    with pytest.raises(clip_hardening.HardeningError):
        clip_hardening.safe_output_path(out_root, "../escape.mp4")

    outside = tmp_path / "outside"
    outside.mkdir()
    sym = out_root / "link_out"
    sym.symlink_to(outside)
    with pytest.raises(clip_hardening.HardeningError, match="Symlink"):
        clip_hardening.safe_output_path(out_root, "link_out", "file.mp4")


def test_loopback_dns_redirect_and_proxy_hardening(monkeypatch):
    """Point 4: Post-DNS loopback check, ignore proxy env vars, reject HTTP redirects."""
    # 1. Redirect from loopback to external host MUST be rejected
    def redirect_handler(_m, _p, _b):
        return (302, b"")

    class _RedirH(http.server.BaseHTTPRequestHandler):
        def do_GET(self_h):
            self_h.send_response(302)
            self_h.send_header("Location", "https://example.com/leak")
            self_h.end_headers()

        def log_message(self_h, *_a):
            pass

    srv = socketserver.TCPServer(("127.0.0.1", 0), _RedirH)
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    try:
        url = f"http://127.0.0.1:{srv.server_address[1]}/health"
        with pytest.raises(clip_hardening.HardeningError, match="redirect"):
            clip_hardening.loopback_request(url, timeout=3.0)
    finally:
        srv.shutdown()
        srv.server_close()

    # 2. Proxy env vars pointing to a dead/external proxy MUST be ignored
    monkeypatch.setenv("HTTP_PROXY", "http://198.51.100.1:9999")
    monkeypatch.setenv("HTTPS_PROXY", "http://198.51.100.1:9999")
    monkeypatch.setenv("ALL_PROXY", "http://198.51.100.1:9999")
    with _StubServer(lambda m, p, _b: (200, b'{"ok":true}')) as ok_srv:
        code, body = clip_hardening.loopback_request(f"{ok_srv.url}/health", timeout=3.0)
        assert code == 200 and b"ok" in body

    # 3. Post-DNS resolution check: if localhost resolves to a public IP, MUST be rejected
    fake_addr = [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("93.184.216.34", 8080))]
    monkeypatch.setattr(socket, "getaddrinfo", lambda *_a, **_kw: fake_addr)
    with pytest.raises(clip_hardening.HardeningError, match="not loopback"):
        clip_hardening.validate_loopback_resolved("http://localhost:8080")
