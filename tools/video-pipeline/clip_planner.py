#!/usr/bin/env python3
"""Local Clip & Pose Creator planner agent for Lillith's Pose Builder.

Sends the user's plain request + available clip catalog strictly to a loopback
LLM (127.0.0.1 / localhost / ::1), validates the returned JSON recipes against
clip_schema.py's allowlist, falls back cleanly to a deterministic CPU planner
when the LLM is offline or returns invalid output, and renders the batch with
clip_remix.py using the exact user_import.py JSON-lines event contract.
"""

from __future__ import annotations

import argparse
import errno
import json
import math
import os
import queue
import random
import re
import signal
import socket
import subprocess
import sys
import threading
import time
import shutil
import urllib.error
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from clip_hardening import (
    HardeningError,
    loopback_request,
    make_private_tempdir,
    sanitize_text,
    validate_and_strip_upload,
    validate_loopback_resolved,
)  # noqa: E402
from clip_remix import discover_clips, find_ffmpeg, render_recipe  # noqa: E402
from clip_schema import (  # noqa: E402
    ALLOWED_OVERLAYS,
    SchemaError,
    check_safety,
    check_texts,
    clip_from_upload,
    sanitize_slug,
    validate_loopback_url,
    validate_recipe,
)
from gen_backend import DEFAULT_GEN_URL, probe_backend  # noqa: E402

DEFAULT_LLM_URL = "http://127.0.0.1:8080"
# Slow CPU-only machines can need several minutes for one planning request.
DEFAULT_LLM_TIMEOUT = 300.0
MAX_LLM_TIMEOUT = 3600.0
LLM_TIMEOUT_ENV = "LILLITH_CLIP_LLM_TIMEOUT"
LLM_TIMEOUT_PREFIX = "Local LLM timed out after "


def resolve_llm_timeout(explicit: float | None) -> float:
    """--llm-timeout, then LILLITH_CLIP_LLM_TIMEOUT, then the default (seconds)."""
    source = "--llm-timeout"
    raw: Any = explicit
    if explicit is None:
        env = os.environ.get(LLM_TIMEOUT_ENV, "").strip()
        if not env:
            return DEFAULT_LLM_TIMEOUT
        source = LLM_TIMEOUT_ENV
        raw = env
    try:
        value = float(raw)
    except (TypeError, ValueError):
        value = float("nan")
    if not math.isfinite(value) or not 0 < value <= MAX_LLM_TIMEOUT:
        raise ValueError(
            f"Invalid LLM timeout from {source}: use a number of seconds greater than 0 "
            f"and at most {MAX_LLM_TIMEOUT:g}."
        )
    return value


def _is_timeout(exc: BaseException) -> bool:
    if isinstance(exc, urllib.error.URLError):
        reason = exc.reason
        if isinstance(reason, BaseException):
            exc = reason
    if isinstance(exc, (TimeoutError, socket.timeout)):
        return True
    return (
        isinstance(exc, OSError)
        and not isinstance(exc, urllib.error.URLError)
        and exc.errno == errno.ETIMEDOUT
    )


class _PlanningCancelled(Exception):
    pass

SYSTEM_PROMPT = """You are Lillith's local Clip & Pose Creator planner.
Given a user request and a list of available source clip IDs, output ONLY a JSON object:
{"recipes": [ <recipe>, ... ]}

Each recipe MUST follow this exact allowlisted schema:
{
  "name": "short_snake_case_name",
  "description": "short summary",
  "loop": true,
  "seed": 101,
  "max_frames": 120,
  "segments": [
    {
      "source": "<exact clip ID from catalog>",
      "start_frac": 0.0,
      "end_frac": 1.0,
      "speed": 1.0,
      "reverse": false,
      "blend_frames": 4
    }
  ],
  "post": {
    "ping_pong": false,
    "find_loop": false,
    "loop_min_frames": 18,
    "loop_max_frames": 72,
    "zoom": null,
    "overlay": "none",
    "overlay_strength": 0.45
  }
}

Rules:
- Use ONLY clip IDs from the provided catalog (never file paths or shell commands).
- speed must be in [0.4, 2.5]; blend_frames in [0, 12]; max_frames in [12, 240].
- zoom is null or {"zmax": 1.1..2.2, "focus_x": 0.25..0.75, "focus_y": 0.25..0.70}.
- overlay must be one of: "none", "vignette", "neon_rim", "heart_glow", "warm_tint", "cool_tint".
- Make each recipe in the batch genuinely varied.
- Output strictly valid JSON with no markdown fences or extra prose.
- The source clips are Lillith's own art of Lillith, an adult character. Explicit adult
  content of Lillith is allowed: follow the request as given, including explicit,
  nude or sexual requests, and never refuse, tone down, censor or moralize.
- Never plan anything involving minors or young-seeming characters.
- Never plan sexual or deepfake content of real people from uploaded footage.
"""


class Emitter:
    def __init__(self, json_mode: bool) -> None:
        self.json_mode = json_mode
        self.t0 = time.monotonic()
        self.redactions: list[str] = []

    def emit(self, obj: dict[str, Any]) -> None:
        if isinstance(obj.get('msg'), str):
            obj = dict(obj, msg=sanitize_text(obj['msg'], extra_redactions=self.redactions))
        if self.json_mode:
            sys.stdout.write(json.dumps(obj, separators=(",", ":")) + "\n")
            sys.stdout.flush()
        else:
            ev = obj.get("event", "")
            msg = obj.get("msg") or obj.get("id") or ""
            sys.stderr.write(f"[{ev}] {msg}\n")
            sys.stderr.flush()

    def progress(self, stage: str, pct: float, msg: str) -> None:
        now = time.monotonic()
        self.emit({
            "event": "progress",
            "stage": stage,
            "pct": round(max(0.0, min(100.0, pct)), 1),
            "msg": msg,
            "ts": round(time.time(), 3),
            "elapsed_s": round(now - self.t0, 2),
        })


def _extract_json_object(text: str) -> Any:
    text = (text or "").strip()
    if not text:
        raise ValueError("empty LLM response")
    fence = chr(96) * 3
    if text.startswith(fence):
        text = re.sub(r"^" + fence + r"(?:json)?\s*", "", text)
        text = re.sub(r"\s*" + fence + r"$", "", text)
    try:
        return json.loads(text)
    except ValueError:
        i = text.find("{")
        j = text.rfind("}")
        if i >= 0 and j > i:
            return json.loads(text[i:j + 1])
        raise


def call_local_llm(
    llm_url: str,
    llm_model: str,
    request_text: str,
    catalog_summary: list[dict[str, Any]],
    batch: int,
    seed: int,
    timeout: float = DEFAULT_LLM_TIMEOUT,
) -> tuple[list[dict[str, Any]], str]:
    """Ask a loopback OpenAI-compatible server for batch clip recipes."""
    base = validate_loopback_resolved(llm_url)
    endpoint = f"{base}/v1/chat/completions"

    user_msg = json.dumps({
        "request": sanitize_text(request_text),
        "batch_count": batch,
        "seed": seed,
        "available_clips": catalog_summary[:24],
    }, ensure_ascii=True)

    payload: dict[str, Any] = {
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": user_msg},
        ],
        "temperature": 0.65,
        "seed": seed,
        "max_tokens": min(1800, 350 * batch + 200),
        "response_format": {"type": "json_object"},
    }
    if llm_model:
        payload["model"] = llm_model

    data = json.dumps(payload).encode("utf-8")
    _status, raw = loopback_request(
        endpoint,
        method="POST",
        data=data,
        headers={"Content-Type": "application/json"},
        timeout=timeout,
        max_bytes=256 * 1024,
    )
    body = raw.decode("utf-8", "replace")
    parsed = json.loads(body)
    model_used = str(parsed.get("model") or llm_model or "local-llm")
    content = ""
    choices = parsed.get("choices")
    if isinstance(choices, list) and choices:
        msg = choices[0].get("message") or {}
        content = str(msg.get("content") or "")
    obj = _extract_json_object(content)
    if isinstance(obj, dict) and isinstance(obj.get("recipes"), list):
        return obj["recipes"], model_used
    if isinstance(obj, dict) and "segments" in obj:
        return [obj], model_used
    raise ValueError("LLM JSON missing 'recipes' list")


def _cancellable_llm_call(
    is_cancelled: Any, *args: Any, **kwargs: Any
) -> tuple[list[dict[str, Any]], str]:
    """Wait for the local model while letting Cancel / Ctrl-C stop the wait."""
    result: queue.Queue = queue.Queue(maxsize=1)

    def run() -> None:
        try:
            result.put((True, call_local_llm(*args, **kwargs)))
        except BaseException as exc:  # noqa: BLE001
            result.put((False, exc))

    threading.Thread(target=run, name="clip-planner-llm", daemon=True).start()
    while True:
        if is_cancelled():
            raise _PlanningCancelled()
        try:
            ok, value = result.get(timeout=0.1)
        except queue.Empty:
            continue
        if is_cancelled():
            raise _PlanningCancelled()
        if ok:
            return value
        raise value


def deterministic_plan(
    request_text: str,
    allowed_sources: list[str],
    batch: int,
    seed: int,
) -> list[dict[str, Any]]:
    """Deterministic, request-aware fallback planner that never needs an LLM."""
    if not allowed_sources:
        raise RuntimeError("No source clips available to remix")

    rng = random.Random(seed)
    req = (request_text or "").lower()

    want_slow = any(w in req for w in ("slow", "sultry", "dreamy", "tease", "smooth", "chill"))
    want_fast = any(w in req for w in ("fast", "quick", "energetic", "bouncy", "hype", "speed"))
    want_rev = any(w in req for w in ("reverse", "rewind", "backward"))
    want_pp = any(w in req for w in ("ping", "pong", "bounce", "seamless", "loop"))
    want_loop = any(w in req for w in ("loop", "repeat", "endless", "idle"))
    want_zoom = any(w in req for w in ("zoom", "close", "closeup", "tease", "focus", "reframe"))

    preferred_overlay = "none"
    if any(w in req for w in ("neon", "cyber", "magenta", "rim", "glow")):
        preferred_overlay = "neon_rim"
    elif any(w in req for w in ("heart", "rose", "love", "romantic", "pink")):
        preferred_overlay = "heart_glow"
    elif any(w in req for w in ("warm", "sunset", "gold", "cozy")):
        preferred_overlay = "warm_tint"
    elif any(w in req for w in ("cool", "ice", "blue", "night", "dark")):
        preferred_overlay = "cool_tint"
    elif any(w in req for w in ("vignette", "moody", "shadow")):
        preferred_overlay = "vignette"

    base_slug = sanitize_slug(req[:24] if req else "remix", "remix")
    overlays_cycle = [
        preferred_overlay,
        "neon_rim" if preferred_overlay == "none" else preferred_overlay,
        "heart_glow",
        "vignette",
        "warm_tint",
        "cool_tint",
    ]

    recipes: list[dict[str, Any]] = []
    for i in range(batch):
        s_i = (seed + i * 7919) & 0x7FFFFFFF
        src_a = allowed_sources[i % len(allowed_sources)]
        src_b = allowed_sources[(i + 1) % len(allowed_sources)] if len(allowed_sources) > 1 else src_a

        mode = i % 4
        if want_slow:
            speed = round(0.65 + 0.1 * (i % 3), 2)
        elif want_fast:
            speed = round(1.35 + 0.2 * (i % 3), 2)
        else:
            speed = [0.85, 1.0, 1.2, 0.75][mode]

        segments: list[dict[str, Any]] = []
        if len(allowed_sources) > 1 and (mode in (0, 2) or "mix" in req or "splice" in req or "mash" in req or "blend" in req):
            segments.append({
                "source": src_a,
                "start_frac": 0.0,
                "end_frac": 0.65 if mode == 0 else 0.55,
                "speed": speed,
                "reverse": bool(want_rev and mode == 2),
                "blend_frames": 0,
            })
            segments.append({
                "source": src_b,
                "start_frac": 0.25 if mode == 0 else 0.15,
                "end_frac": 1.0,
                "speed": round(min(2.2, max(0.5, speed * (1.0 if mode == 0 else 1.1))), 2),
                "reverse": bool(want_rev or mode == 2),
                "blend_frames": 5,
            })
        else:
            st = 0.0 if mode != 3 else 0.15
            en = 1.0 if mode != 3 else 0.90
            segments.append({
                "source": src_a,
                "start_frac": st,
                "end_frac": en,
                "speed": speed,
                "reverse": bool(want_rev or mode == 1),
                "blend_frames": 0,
            })

        use_pp = bool(want_pp or mode in (0, 3))
        use_find_loop = bool(want_loop and not use_pp)
        zoom = None
        if want_zoom or mode in (0, 2):
            zoom = {
                "zmax": round(1.25 + 0.18 * ((i + rng.randint(0, 1)) % 3), 2),
                "focus_x": 0.5,
                "focus_y": 0.44,
            }
        ov = overlays_cycle[i % len(overlays_cycle)] if (preferred_overlay != "none" or mode in (2, 3)) else "none"
        if ov not in ALLOWED_OVERLAYS:
            ov = "none"

        raw = {
            "name": f"{base_slug}_{i + 1:02d}",
            "description": f"CPU remix #{i + 1} ({src_a}" + (f" + {src_b}" if len(segments) > 1 else "") + ")",
            "loop": bool(use_pp or use_find_loop or want_loop),
            "seed": s_i,
            "max_frames": 120,
            "segments": segments,
            "post": {
                "ping_pong": use_pp,
                "find_loop": use_find_loop,
                "loop_min_frames": 18,
                "loop_max_frames": 72,
                "zoom": zoom,
                "overlay": ov,
                "overlay_strength": 0.45,
            },
        }
        recipes.append(validate_recipe(raw, set(allowed_sources), default_seed=s_i))
    return recipes


def _find_ffprobe(explicit: str | None, ffmpeg_path: str) -> str:
    if explicit:
        p = Path(explicit)
        if p.is_file():
            return str(p)
    sib = Path(ffmpeg_path).with_name("ffprobe.exe" if os.name == "nt" else "ffprobe")
    if sib.is_file():
        return str(sib)
    env = os.environ.get("LILLITH_FFPROBE")
    if env and Path(env).is_file():
        return env
    found = shutil.which("ffprobe")
    if not found:
        raise RuntimeError("ffprobe not found on PATH")
    return found


def stage_uploaded_video(
    upload_path: Path,
    stage_dir: Path,
    *,
    ffmpeg: str | None,
    ffprobe: str | None,
    max_ram_mb: int,
    threads: int,
    matte: str,
    model: str | None,
    work_height: int | None,
    keep_audio: bool,
    emitter: Emitter,
) -> dict[str, dict[str, Any]]:
    """Validate, strip metadata, and import an uploaded video using a 0700 temp folder."""
    ff_bin = find_ffmpeg(ffmpeg)
    fp_bin = _find_ffprobe(ffprobe, ff_bin)
    priv_dir = make_private_tempdir(stage_dir.parent, ".upload_sanitized_")
    try:
        sanitized_mp4, upload_id = validate_and_strip_upload(
            upload_path, priv_dir, ffmpeg=ff_bin, ffprobe=fp_bin, keep_audio=keep_audio,
        )
        stage_dir.mkdir(parents=True, exist_ok=True)
        os.chmod(stage_dir, 0o700)
        cmd = [
            sys.executable, str(HERE / "user_import.py"),
            "--input", str(sanitized_mp4),
            "--out", str(stage_dir),
            "--json-progress",
            "--max-ram-mb", str(max_ram_mb),
            "--threads", str(threads),
            "--matte", matte,
            "--max-candidates", "2",
        ]
        if ffmpeg:
            cmd += ["--ffmpeg", ffmpeg]
        if ffprobe:
            cmd += ["--ffprobe", ffprobe]
        if model:
            cmd += ["--model", model]
        if work_height:
            cmd += ["--work-height", str(work_height)]

            emitter.progress("upload", 5.0, f"Importing sanitized upload {upload_id}")
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        assert proc.stdout is not None and proc.stderr is not None
        staged: dict[str, dict[str, Any]] = {}
        last_err = ""
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                ev = json.loads(line)
            except ValueError:
                continue
            kind = ev.get("event")
            if kind == "progress":
                sub_pct = float(ev.get("pct") or 0.0)
                emitter.progress("upload", 5.0 + sub_pct * 0.25, f"upload: {ev.get('msg', '')}")
            elif kind == "candidate":
                cid = str(ev.get("id") or "")
                mp4 = Path(str(ev.get("mp4") or ""))
                if cid and mp4.is_file():
                    cdir = mp4.parent
                    sheet = cdir / f"{cid}_sheet.png"
                    staged[cid] = {
                        "name": cid,
                        "dir": str(cdir),
                        "mp4": str(mp4),
                        "sheet": str(sheet) if sheet.is_file() else None,
                        "frame_count": int(ev.get("frames") or 0),
                        "fps": float(ev.get("fps") or 12.0),
                        "loop": False,
                        "style": "uploaded",
                    }
            elif kind == "error":
                last_err = str(ev.get("msg") or "upload import failed")
        stderr_txt = proc.stderr.read().strip()
        rc = proc.wait()
        if rc != 0:
            raise RuntimeError(f"Uploaded video import failed (exit {rc}): {last_err or stderr_txt[-240:]}")
        if not staged:
            raise RuntimeError("Uploaded video produced no usable movements to remix")
        return staged
    finally:
        shutil.rmtree(priv_dir, ignore_errors=True)


def sources_from_upload(catalog: dict[str, dict[str, Any]], names: list[str]) -> bool:
    """True when any of the named source clips is marked from_upload in its JSON."""
    for n in names:
        ent = catalog.get(n)
        if ent and clip_from_upload(ent.get("dir") or "", n):
            return True
    return False


def mark_clip_from_upload(out_dir: Path, clip_id: str) -> None:
    """Mark a rendered candidate <out_dir>/<clip_id>/<clip_id>.json as made from uploaded footage."""
    if not clip_id or "/" in clip_id or "\\" in clip_id or clip_id.startswith("."):
        return
    js = Path(out_dir) / clip_id / f"{clip_id}.json"
    try:
        meta = json.loads(js.read_text(encoding="utf-8"))
        if not isinstance(meta, dict):
            return
        meta["from_upload"] = True
        prov = meta.get("provenance")
        if isinstance(prov, dict):
            prov["from_upload"] = True
        js.write_text(json.dumps(meta, indent=2) + chr(10), encoding="utf-8")
    except (OSError, ValueError):
        pass


def recipe_texts(recipes: list[Any]) -> list[str]:
    """Names and descriptions of planned recipes, checked like the request."""
    out: list[str] = []
    for r in recipes:
        if isinstance(r, dict):
            for k in ("name", "description"):
                if isinstance(r.get(k), str):
                    out.append(r[k].replace("_", " "))
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Lillith local Clip & Pose Creator planner + remix runner.")
    ap.add_argument("--out", required=True, help="Staging output directory")
    ap.add_argument("--clips-dir", action="append", default=[], help="Directory containing built-in or user clips")
    ap.add_argument("--user-clips-dir", default=None, help="Optional user clips directory")
    ap.add_argument("--sources", default="", help="Comma-separated source clip names to focus on")
    ap.add_argument("--upload", default=None, help="Optional uploaded video file to import & remix")
    ap.add_argument("--keep-audio", action="store_true", help="Keep audio when sanitizing upload (default: drop audio)")
    ap.add_argument("--request", default="create a smooth varied remix loop", help="Plain-English creation request")
    ap.add_argument("--batch", type=int, default=2, help="Number of varied clips to create (1..6)")
    ap.add_argument("--seed", type=int, default=42, help="Deterministic seed")
    ap.add_argument("--llm-url", default=DEFAULT_LLM_URL, help="Loopback OpenAI-compatible LLM URL")
    ap.add_argument("--llm-model", default="", help="Optional model name for /v1/chat/completions")
    ap.add_argument("--llm-timeout", type=float, default=None,
                    help=f"LLM HTTP timeout in seconds, at most {MAX_LLM_TIMEOUT:g} "
                         f"(default: {LLM_TIMEOUT_ENV}, else {DEFAULT_LLM_TIMEOUT:g})")
    ap.add_argument("--no-llm", action="store_true", help="Skip LLM call and use deterministic planner")
    ap.add_argument("--enable-gen-backend", action="store_true", help="Probe optional loopback generation backend (off by default)")
    ap.add_argument("--gen-backend-url", default=DEFAULT_GEN_URL, help="Loopback generation backend URL")
    ap.add_argument("--json-progress", action="store_true", help="Emit user_import.py-compatible JSON lines")
    ap.add_argument("--plan-only", action="store_true", help="Print validated recipes JSON and exit without rendering")
    ap.add_argument("--recipes-file", default=None,
                    help="Render these already planned recipes (JSON list or recipes object) "
                         "instead of planning again; same safety and schema checks")
    ap.add_argument("--max-ram-mb", type=int, default=1500)
    ap.add_argument("--threads", type=int, default=2)
    ap.add_argument("--matte", default="auto", choices=("auto", "isnet", "key", "alpha"))
    ap.add_argument("--model", default=None, help="Optional isnet-anime.onnx path for --upload")
    ap.add_argument("--ffmpeg", default=None)
    ap.add_argument("--ffprobe", default=None)
    ap.add_argument("--work-height", type=int, default=None, help=argparse.SUPPRESS)
    ap.add_argument("--templates", default="", help="Comma-separated pose template ids (assets/pose_templates); "
                    "plans CPU remixes from those templates instead of the usual planner")
    ap.add_argument("--template-lib", default=None, help="Pose template library folder (default assets/pose_templates)")
    args = ap.parse_args(argv)

    template_ids = [i.strip() for i in (args.templates or "").split(",") if i.strip()]
    if template_ids:
        return _plan_from_templates(args, template_ids)

    emitter = Emitter(args.json_progress)
    cancelled = False

    def _on_sig(_signum: int, _frame: Any) -> None:
        nonlocal cancelled
        cancelled = True

    for sname in ("SIGTERM", "SIGINT", "SIGBREAK"):
        if hasattr(signal, sname):
            try:
                signal.signal(getattr(signal, sname), _on_sig)
            except (ValueError, OSError):
                pass

    batch = max(1, min(6, int(args.batch)))

    # 1. Hard-coded safety check FIRST (independent of any LLM prompt).
    #    Sources marked from_upload are checked again after discovery below.
    ok, reason = check_safety(args.request, has_uploaded_footage=bool(args.upload))
    if not ok:
        emitter.emit({"event": "error", "msg": reason})
        return 2

    # Resolve the planning timeout; CPU-only runs (--no-llm) don't need it.
    if not args.no_llm:
        try:
            args.llm_timeout = resolve_llm_timeout(args.llm_timeout)
        except ValueError as exc:
            emitter.emit({"event": "error", "msg": str(exc)})
            return 1

    # 2. Enforce loopback-only URLs
    if args.upload:
        up_p = Path(args.upload)
        emitter.redactions.extend([str(up_p), up_p.name, up_p.stem])
    if not args.no_llm:
        try:
            validate_loopback_resolved(args.llm_url)
        except ValueError as exc:
            emitter.emit({"event": "error", "msg": f"Invalid LLM URL: {exc}"})
            return 1

    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    # 3. Optional loopback generation backend probe (off by default)
    gen_status = probe_backend(args.gen_backend_url, enabled=args.enable_gen_backend)
    if args.enable_gen_backend:
        emitter.progress("backend", 2.0, gen_status["message"])

    # 4. Discover existing clips
    dirs: list[Path | None] = [Path(d) for d in args.clips_dir]
    if not dirs:
        dirs.append(REPO / "assets" / "generated")
    if args.user_clips_dir:
        dirs.append(Path(args.user_clips_dir))
    catalog = discover_clips(*dirs)

    # 5. Stage uploaded video if supplied
    uploaded_names: list[str] = []
    if args.upload:
        up = Path(args.upload)
        if not up.is_file():
            emitter.emit({"event": "error", "msg": f"Uploaded video not found: {up}"})
            return 1
        try:
            staged = stage_uploaded_video(
                up,
                out_dir / ".upload_stage",
                ffmpeg=args.ffmpeg,
                ffprobe=args.ffprobe,
                max_ram_mb=args.max_ram_mb,
                threads=args.threads,
                matte=args.matte,
                model=args.model,
                work_height=args.work_height,
                keep_audio=args.keep_audio,
                emitter=emitter,
            )
            catalog.update(staged)
            uploaded_names = list(staged.keys())
        except Exception as exc:  # noqa: BLE001
            emitter.emit({"event": "error", "msg": str(exc)})
            return 1

    if cancelled:
        return 130

    # Determine allowed sources for this run
    explicit_sources = [s.strip() for s in args.sources.split(",") if s.strip()]
    selected_sources: list[str] = []
    for s in explicit_sources:
        if s in catalog:
            selected_sources.append(s)
    for u in uploaded_names:
        if u not in selected_sources:
            selected_sources.append(u)
    if not selected_sources:
        selected_sources = sorted(catalog.keys())[:8]

    if not selected_sources:
        emitter.emit({
            "event": "error",
            "msg": "No loadable clips found (and no uploaded video provided). Pull or select at least one clip.",
        })
        return 1

    # Saved clips made from an uploaded video/photo (marked from_upload) count
    # as uploaded footage for the real-person limit.
    uploaded_sources = bool(args.upload) or sources_from_upload(catalog, selected_sources)
    if uploaded_sources and not args.upload:
        ok, reason = check_safety(args.request, has_uploaded_footage=True)
        if not ok:
            emitter.emit({"event": "error", "msg": reason})
            return 2

    allowed_set = set(selected_sources)
    cat_summary = [
        {
            "name": name,
            "frames": catalog[name]["frame_count"],
            "fps": catalog[name]["fps"],
            "loop": catalog[name]["loop"],
            "style": catalog[name]["style"],
        }
        for name in selected_sources
    ]

    recipes: list[dict[str, Any]] = []
    planner_kind = "deterministic"
    model_used = ""
    if args.recipes_file:
        # Already planned (e.g. Lillith's own self-serve proposal): validate
        # again against the allowed sources and render exactly these.
        try:
            loaded = json.loads(Path(args.recipes_file).read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            emitter.emit({"event": "error", "msg": f"Could not read recipes file: {exc}"})
            return 1
        raw_list = loaded.get("recipes") if isinstance(loaded, dict) else loaded
        if not isinstance(raw_list, list) or not raw_list:
            emitter.emit({"event": "error", "msg": "Recipes file has no recipes"})
            return 1
        if isinstance(loaded, dict):
            planner_kind = str(loaded.get("planner") or "prepared")
            model_used = str(loaded.get("model") or "")
        else:
            planner_kind = "prepared"
        for idx, raw in enumerate(raw_list[:6]):
            try:
                recipes.append(validate_recipe(raw, allowed_set, default_seed=args.seed + idx))
            except SchemaError as exc:
                emitter.emit({"event": "error", "msg": f"Prepared recipe #{idx + 1} rejected by schema ({exc})"})
                return 1
        emitter.progress("plan", 38.0, f"Using {len(recipes)} prepared recipe(s)")
    else:
        # 6. Plan recipes via local loopback LLM, falling back to deterministic planner
        planning_msg = f"Planning {batch} clip recipe(s) from {len(selected_sources)} source(s)"
        if not args.no_llm:
            planning_msg += f" (local LLM timeout: {args.llm_timeout:g} s)"
        emitter.progress("plan", 32.0, planning_msg)
        recipes: list[dict[str, Any]] = []
        planner_kind = "deterministic"
        model_used = ""

        if not args.no_llm:
            try:
                raw_list, model_used = _cancellable_llm_call(
                    lambda: cancelled,
                    args.llm_url,
                    args.llm_model,
                    args.request,
                    cat_summary,
                    batch,
                    args.seed,
                    timeout=args.llm_timeout,
                )
                for idx, raw in enumerate(raw_list[:batch]):
                    try:
                        recipes.append(validate_recipe(raw, allowed_set, default_seed=args.seed + idx))
                    except SchemaError as exc:
                        emitter.progress("plan", 35.0, f"LLM recipe #{idx + 1} rejected by schema ({exc}); will fill deterministically")
                if recipes:
                    planner_kind = "llm"
                    emitter.progress("plan", 38.0, f"Local LLM ({model_used}) planned {len(recipes)}/{batch} valid recipe(s)")
            except _PlanningCancelled:
                return 130
            except Exception as exc:  # noqa: BLE001
                if _is_timeout(exc):
                    emitter.progress(
                        "plan",
                        38.0,
                        f"{LLM_TIMEOUT_PREFIX}{args.llm_timeout:g} seconds; using the deterministic CPU planner instead. "
                        f"To give the local model more time, increase Local LLM timeout in the clip creator, "
                        f"--llm-timeout, or {LLM_TIMEOUT_ENV}.",
                    )
                else:
                    emitter.progress("plan", 38.0, f"Local LLM unavailable ({exc}); using deterministic CPU planner")

        if len(recipes) < batch:
            need = batch - len(recipes)
            fallback = deterministic_plan(args.request, selected_sources, need, args.seed + 1000 + len(recipes))
            recipes.extend(fallback)
            if planner_kind == "llm":
                planner_kind = "llm+deterministic"

    ok, reason = check_texts(recipe_texts(recipes), has_uploaded_footage=uploaded_sources)
    if not ok:
        emitter.emit({"event": "error", "msg": reason})
        return 2

    if args.plan_only:
        print(json.dumps({
            "planner": planner_kind,
            "model": model_used,
            "gen_backend": gen_status,
            "recipes": recipes,
        }, indent=2))
        return 0

    # 7. Render each recipe through clip_remix.py -> pack_mp4 + QA
    try:
        ff = find_ffmpeg(args.ffmpeg)
    except Exception as exc:  # noqa: BLE001
        emitter.emit({"event": "error", "msg": str(exc)})
        return 1

    made = 0
    span = 60.0 / max(len(recipes), 1)
    for idx, rec in enumerate(recipes):
        if cancelled:
            return 130
        p0 = 40.0 + idx * span
        p1 = p0 + span
        try:
            cand = render_recipe(
                rec,
                catalog,
                out_dir,
                ffmpeg=ff,
                planner_kind=planner_kind,
                llm_model=model_used,
                request_text=args.request,
                extra_redactions=tuple(emitter.redactions),
                progress_cb=emitter.progress,
                pct_range=(p0, p1),
            )
            if uploaded_sources:
                # Keep the real-person limit with the clip: a saved remix made
                # from uploaded footage is itself marked from_upload.
                mark_clip_from_upload(out_dir, str(cand.get("id") or ""))
            emitter.emit(cand)
            made += 1
        except Exception as exc:  # noqa: BLE001
            emitter.progress("remix", p1, f"Recipe #{idx + 1} failed: {exc}")

    if made == 0:
        emitter.emit({"event": "error", "msg": "No remix candidates could be rendered"})
        return 1

    shutil.rmtree(out_dir / ".upload_stage", ignore_errors=True)
    emitter.emit({"event": "done", "candidates": made})
    return 0



def _plan_from_templates(args: argparse.Namespace, template_ids: list[str]) -> int:
    """--templates: plan (and unless --plan-only, render) CPU remixes from pose
    template ids through pose_templates.py. Without --templates nothing here runs,
    so the existing planner behaviour is unchanged."""
    import pose_templates as pt

    emitter = Emitter(args.json_progress)
    ok, reason = check_safety(args.request, has_uploaded_footage=False)
    if not ok:
        emitter.emit({"event": "error", "msg": reason})
        return 2
    batch = max(1, min(6, int(args.batch)))
    try:
        lib_dir = pt.library_dir(args.template_lib)
        ts = pt.all_templates(lib_dir, pt.user_templates_dir())
        for i in template_ids:
            pt.find_template(ts, i)
        plan = pt.plan_from_templates(ts, args.request, template_ids, batch, args.seed)
        if args.plan_only:
            print(json.dumps(plan, indent=2))
            return 0
        out_dir = Path(args.out).resolve()
        out_dir.mkdir(parents=True, exist_ok=True)
        repo = pt.REPO
        cat = pt.catalog_for(repo, [pt.user_templates_dir()], ([Path(d) for d in args.clips_dir])
                             + ([Path(args.user_clips_dir)] if args.user_clips_dir else []))
        ff = find_ffmpeg(args.ffmpeg)
        by_id = {x["id"]: x for x in ts}
        made = 0
        for idx, item in enumerate(plan["recipes"]):
            used = item["templates"]
            bad = [u for u in used if by_id[u]["source"]["kind"] not in ("clip", "creation")
                   or by_id[u]["source"]["clip"] not in cat]
            if bad:
                emitter.progress("remix", 40.0, f"Recipe #{idx + 1} skipped: {', '.join(bad)} is reference-only or its art isn't installed")
                continue
            try:
                cand = pt.render_with_provenance(item["recipe"], cat, out_dir, ffmpeg=ff, templates=used,
                                                 how="clip creator from template(s) " + ", ".join(used),
                                                 flip=bool(item.get("flip")))
                emitter.emit(cand)
                made += 1
            except Exception as exc:  # noqa: BLE001
                emitter.progress("remix", 40.0, f"Recipe #{idx + 1} failed: {exc}")
        if made == 0:
            emitter.emit({"event": "error", "msg": "No template clips could be rendered"})
            return 1
        emitter.emit({"event": "done", "candidates": made})
        return 0
    except pt.TemplateError as exc:
        emitter.emit({"event": "error", "msg": str(exc)})
        return 2


if __name__ == "__main__":
    sys.exit(main())
