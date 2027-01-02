"""Clip planner timeouts, using only fake loopback servers."""

from __future__ import annotations

import http.server
import json
import os
import socket
import subprocess
import sys
import threading
import urllib.error
from pathlib import Path

import pytest

PIPE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PIPE))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import clip_planner  # noqa: E402
from test_clip_creator import _make_synthetic_clip  # noqa: E402


@pytest.fixture(autouse=True)
def clean_env(monkeypatch):
    monkeypatch.delenv(clip_planner.LLM_TIMEOUT_ENV, raising=False)


@pytest.fixture
def clips(tmp_path):
    root = tmp_path / "clips"
    _make_synthetic_clip(root, "idle_alpha", 2)
    return root


class FakeLLM:
    def __init__(self, mode="ok", delay=0.0):
        self.mode = mode
        self.delay = delay
        self.received = threading.Event()
        self.release = threading.Event()
        self.requests = 0
        fake = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                self.rfile.read(int(self.headers.get("Content-Length") or 0))
                fake.requests += 1
                fake.received.set()
                recipe = {
                    "name": "from_fake_llm",
                    "description": "planned by fake server",
                    "segments": [{"source": "idle_alpha"}],
                }
                body = json.dumps({
                    "model": "fake-local",
                    "choices": [{"message": {"content": json.dumps({"recipes": [recipe, recipe]})}}],
                }).encode()
                try:
                    if fake.mode == "stall":
                        fake.release.wait(20)
                    elif fake.delay:
                        fake.release.wait(fake.delay)
                    if fake.mode == "invalid":
                        body = b"not json"
                    self.send_response(503 if fake.mode == "error" else 200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    if fake.mode == "stall_body":
                        self.wfile.write(body[:5])
                        self.wfile.flush()
                        fake.release.wait(20)
                    else:
                        self.wfile.write(body)
                except (BrokenPipeError, ConnectionResetError):
                    pass

            def log_message(self, *_args):
                pass

        class Server(http.server.ThreadingHTTPServer):
            daemon_threads = True

        self.server = Server(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        self.thread = threading.Thread(
            target=self.server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True
        )

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *_exc):
        self.release.set()
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(2)


def args_for(tmp_path, clips, url, *extra):
    return [
        "--out", str(tmp_path / "out"),
        "--clips-dir", str(clips),
        "--request", "smooth remix loop",
        "--batch", "2",
        "--llm-url", url,
        "--plan-only",
        *extra,
    ]


def run_cli(tmp_path, clips, url, *extra, env_timeout=None, json_progress=False):
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    env.pop(clip_planner.LLM_TIMEOUT_ENV, None)
    if env_timeout is not None:
        env[clip_planner.LLM_TIMEOUT_ENV] = env_timeout
    args = args_for(tmp_path, clips, url, *extra)
    if json_progress:
        # Rendering is not needed to read the JSON-lines planning events.
        args.append("--json-progress")
    return subprocess.run(
        [sys.executable, str(PIPE / "clip_planner.py"), *args],
        capture_output=True, text=True, env=env, timeout=30, check=False,
    )


@pytest.mark.parametrize(
    "extra, env_timeout, expected",
    [
        ([], None, 300.0),
        ([], "", 300.0),
        ([], "600", 600.0),
        (["--llm-timeout", "45"], None, 45.0),
        (["--llm-timeout", "900"], "600", 900.0),
        (["--llm-timeout", "3600"], "invalid", 3600.0),
    ],
)
def test_timeout_precedence(tmp_path, clips, monkeypatch, capsys, extra, env_timeout, expected):
    seen = []
    real = clip_planner.loopback_request

    def record(*args, **kwargs):
        seen.append(kwargs["timeout"])
        return real(*args, **kwargs)

    monkeypatch.setattr(clip_planner, "loopback_request", record)
    if env_timeout is not None:
        monkeypatch.setenv(clip_planner.LLM_TIMEOUT_ENV, env_timeout)
    with FakeLLM(delay=0.1) as srv:
        rc = clip_planner.main(args_for(tmp_path, clips, srv.url, *extra))
    assert rc == 0
    assert seen == [expected]
    assert json.loads(capsys.readouterr().out)["planner"] == "llm"


@pytest.mark.parametrize("mode", ["stall", "stall_body"])
@pytest.mark.parametrize("from_env", [False, True])
def test_timeout_warns_and_uses_deterministic_fallback(tmp_path, clips, mode, from_env):
    with FakeLLM(mode=mode) as srv:
        p = run_cli(
            tmp_path, clips, srv.url,
            *([] if from_env else ["--llm-timeout", "0.3"]),
            env_timeout="0.3" if from_env else "20",
        )
        assert srv.requests == 1
    assert p.returncode == 0, p.stderr
    plan = json.loads(p.stdout)
    assert plan["planner"] == "deterministic"
    assert plan["model"] == ""
    assert plan["recipes"] == clip_planner.deterministic_plan(
        "smooth remix loop", ["idle_alpha"], 2, 1042
    )
    assert "Local LLM timed out after 0.3 seconds" in p.stderr
    assert "deterministic CPU planner instead" in p.stderr
    assert "--llm-timeout" in p.stderr


def test_timeout_is_a_json_progress_event(tmp_path, clips, monkeypatch, capsys):
    # Read the emitted events directly; --json-progress is what the desktop GUI uses.
    with FakeLLM(mode="stall") as srv:
        args = args_for(tmp_path, clips, srv.url, "--llm-timeout", "0.2")
        args += ["--json-progress"]
        rc = clip_planner.main(args)
    assert rc == 0
    events = [
        json.loads(line)
        for line in capsys.readouterr().out.splitlines()
        if line.startswith('{"event"')
    ]
    warnings = [e for e in events if "timed out" in e.get("msg", "")]
    assert len(warnings) == 1
    assert warnings[0]["event"] == "progress"
    assert warnings[0]["stage"] == "plan"
    assert warnings[0]["msg"].startswith(clip_planner.LLM_TIMEOUT_PREFIX)


def test_wrapped_connection_timeout_is_recognized(tmp_path, clips, monkeypatch, capsys):
    def fail(*_args, **_kwargs):
        raise urllib.error.URLError(socket.timeout("timed out"))

    monkeypatch.setattr(clip_planner, "loopback_request", fail)
    assert clip_planner.main(args_for(tmp_path, clips, "http://127.0.0.1:9")) == 0
    out = capsys.readouterr()
    assert "Local LLM timed out after 300 seconds" in out.err
    assert json.loads(out.out)["planner"] == "deterministic"


@pytest.mark.parametrize("mode", ["offline", "invalid", "error"])
def test_other_failures_keep_existing_fallback(tmp_path, clips, mode):
    if mode == "offline":
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            url = f"http://127.0.0.1:{s.getsockname()[1]}"
            # Bound but not listening: connections are refused on Linux.
            p = run_cli(tmp_path, clips, url)
    else:
        with FakeLLM(mode=mode) as srv:
            p = run_cli(tmp_path, clips, srv.url)
    assert p.returncode == 0, p.stderr
    assert json.loads(p.stdout)["planner"] == "deterministic"
    assert "Local LLM unavailable" in p.stderr
    assert "timed out" not in p.stderr


@pytest.mark.parametrize("bad", ["0", "-1", "nan", "inf", "3601"])
@pytest.mark.parametrize("from_env", [False, True])
def test_invalid_timeout_is_rejected_before_request(tmp_path, clips, bad, from_env):
    with FakeLLM() as srv:
        p = run_cli(
            tmp_path, clips, srv.url,
            *([] if from_env else [f"--llm-timeout={bad}"]),
            env_timeout=bad if from_env else None,
            json_progress=True,
        )
        assert srv.requests == 0
    assert p.returncode == 1, p.stderr
    event = json.loads(p.stdout)
    assert event["event"] == "error"
    assert "Invalid LLM timeout" in event["msg"]


def test_invalid_environment_value_and_no_llm(tmp_path, clips):
    p = run_cli(tmp_path, clips, "http://127.0.0.1:9", env_timeout="soon")
    assert p.returncode == 1
    assert clip_planner.LLM_TIMEOUT_ENV in p.stderr
    p = run_cli(tmp_path, clips, "http://127.0.0.1:9", "--no-llm", env_timeout="soon")
    assert p.returncode == 0, p.stderr
    assert json.loads(p.stdout)["planner"] == "deterministic"


@pytest.mark.skipif(os.name != "posix", reason="POSIX signals")
@pytest.mark.parametrize("signame", ["SIGTERM", "SIGINT"])
def test_cancel_stops_waiting_for_slow_model(tmp_path, clips, signame):
    import signal

    with FakeLLM(mode="stall") as srv:
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        proc = subprocess.Popen(
            [sys.executable, str(PIPE / "clip_planner.py"),
             *args_for(tmp_path, clips, srv.url)],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env,
        )
        try:
            assert srv.received.wait(15)
            proc.send_signal(getattr(signal, signame))
            out, err = proc.communicate(timeout=4)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.communicate()
    assert proc.returncode == 130, err
    assert out == ""
