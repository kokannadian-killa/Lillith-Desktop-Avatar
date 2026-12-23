#!/usr/bin/env python3
"""Security & anonymity hardening helpers for Lillith's Clip & Pose Creator.

Enforces in code:
1. Metadata stripping on uploaded videos/images and on all outputs; audio dropped by default.
2. Anonymous provenance, recipes, logs, and planner prompts (no username, home path,
   hostname, or original upload filename — neutral content-hash IDs only).
3. Untrusted upload validation (allowlisted types, size/duration/resolution/frame caps,
   ffmpeg/ffprobe arg lists with -protocol_whitelist file, no playlists/external refs,
   timeouts, 0700 owner-only temp dirs cleaned up afterwards, path traversal & symlink guards).
4. Loopback-only HTTP client verified after parsing AND DNS resolution, ignoring proxy
   environment variables and rejecting all HTTP redirects.
"""

from __future__ import annotations

import getpass
import hashlib
import ipaddress
import json
import os
import re
import socket
import subprocess
import tempfile
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Iterable
from urllib.parse import urlparse


class HardeningError(ValueError):
    """Raised when a security, anonymity, or untrusted-input check fails."""


ALLOWED_UPLOAD_EXTS = frozenset({".mp4", ".mov", ".webm", ".gif", ".png", ".jpg", ".jpeg", ".webp"})
FORBIDDEN_FORMATS = frozenset({
    "hls", "applehttp", "dash", "concat", "m3u8", "rtsp", "rtp", "sdp", "http", "https", "tty",
})

DEFAULT_MAX_UPLOAD_BYTES = 512 * 1024 * 1024  # 512 MB
DEFAULT_MAX_DURATION_S = 300.0                # 5 minutes
DEFAULT_MAX_WIDTH = 3840
DEFAULT_MAX_HEIGHT = 2160
DEFAULT_MAX_FRAMES = 9000


class _NoRedirectHandler(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise HardeningError(f"HTTP redirect ({code}) rejected by loopback-only policy")


def validate_loopback_resolved(url: str) -> str:
    """Validate URL is http(s) loopback AND that every resolved IP is loopback."""
    raw = (url or "").strip()
    if not raw:
        raise HardeningError("Empty URL")
    parsed = urlparse(raw)
    if parsed.scheme not in ("http", "https"):
        raise HardeningError(f"Disallowed URL scheme {parsed.scheme!r}")
    if parsed.username or parsed.password:
        raise HardeningError("Credentials in URL are not allowed")
    host = (parsed.hostname or "").strip().lower()
    if not host:
        raise HardeningError("URL has no hostname")

    # Reject non-localhost hostnames that are not literal loopback IPs before resolving,
    # AND still resolve via getaddrinfo so /etc/hosts overrides cannot escape loopback.
    if host != "localhost":
        try:
            ip = ipaddress.ip_address(host)
        except ValueError as exc:
            raise HardeningError(f"Non-loopback host {host!r} rejected (loopback only)") from exc
        if not ip.is_loopback:
            raise HardeningError(f"Non-loopback IP {host!r} rejected (loopback only)")

    port = parsed.port or (443 if parsed.scheme == "https" else 80)
    try:
        infos = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
    except OSError as exc:
        raise HardeningError(f"Failed to resolve loopback host {host!r}: {exc}") from exc
    if not infos:
        raise HardeningError(f"No address resolved for {host!r}")
    for info in infos:
        sockaddr = info[4]
        resolved_ip = sockaddr[0]
        try:
            ip_obj = ipaddress.ip_address(resolved_ip.split("%")[0])
        except ValueError as exc:
            raise HardeningError(f"Invalid resolved address {resolved_ip!r}") from exc
        if not ip_obj.is_loopback:
            raise HardeningError(
                f"Resolved address {resolved_ip!r} for {host!r} is not loopback"
            )
    return raw.rstrip("/")


def loopback_request(
    url: str,
    *,
    method: str = "GET",
    data: bytes | None = None,
    headers: dict[str, str] | None = None,
    timeout: float = 10.0,
    max_bytes: int = 256 * 1024,
) -> tuple[int, bytes]:
    """Perform an HTTP request strictly to loopback, ignoring proxies and rejecting redirects."""
    clean_url = validate_loopback_resolved(url)
    opener = urllib.request.build_opener(
        urllib.request.ProxyHandler({}),
        _NoRedirectHandler(),
    )
    req = urllib.request.Request(clean_url, data=data, headers=headers or {}, method=method)
    with opener.open(req, timeout=timeout) as resp:
        return int(resp.status), resp.read(max_bytes)


def content_hash_id(path: Path, prefix: str = "upload") -> str:
    """Return a neutral content-hash ID (no original filename or path)."""
    h = hashlib.sha256()
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return f"{prefix}_{h.hexdigest()[:12]}"


def sanitize_text(text: str, *, extra_redactions: Iterable[str] = ()) -> str:
    """Scrub usernames, home paths, hostnames, and original filenames from logs/provenance."""
    out = str(text or "")
    if not out:
        return out

    # Explicit extra strings (e.g. original upload path / filename / stem)
    extras = sorted({str(x) for x in extra_redactions if x and len(str(x)) >= 2}, key=len, reverse=True)
    for item in extras:
        out = out.replace(item, "[redacted]")

    # Generic home directory patterns (Linux, macOS, Windows)
    out = re.sub(r"/home/[A-Za-z0-9._-]+", "/home/[redacted]", out)
    out = re.sub(r"/Users/[A-Za-z0-9._-]+", "/Users/[redacted]", out)
    out = re.sub(r"[A-Za-z]:\\Users\\[^\\/\s]+", lambda _m: "C:\\Users\\[redacted]", out)

    # Current home path, username, hostname
    home_str = str(Path.home())
    if len(home_str) >= 3:
        out = out.replace(home_str, "[home]")

    for candidate in (
        os.environ.get("USER", ""),
        os.environ.get("USERNAME", ""),
        _safe_getuser(),
        _safe_hostname(),
    ):
        c = (candidate or "").strip()
        if len(c) >= 3:
            out = re.sub(r"\b" + re.escape(c) + r"\b", "[redacted]", out)
    return out


def _safe_getuser() -> str:
    try:
        return getpass.getuser()
    except Exception:
        return ""


def _safe_hostname() -> str:
    try:
        return socket.gethostname()
    except Exception:
        return ""


def safe_output_path(root: Path, *parts: str) -> Path:
    """Resolve an output path strictly inside root, blocking traversal and symlink escapes."""
    root_real = root.resolve()
    if root.is_symlink():
        raise HardeningError("Output root must not be a symlink")
    cur = root_real
    for raw_part in parts:
        part = str(raw_part)
        if not part or "\x00" in part or part in (".", ".."):
            raise HardeningError(f"Unsafe path component: {part!r}")
        if "/" in part or "\\" in part or os.path.isabs(part):
            raise HardeningError(f"Path traversal component rejected: {part!r}")
        cur = cur / part
        if cur.is_symlink():
            raise HardeningError(f"Symlink escape rejected at output path: {part!r}")
    resolved = cur.resolve()
    try:
        resolved.relative_to(root_real)
    except ValueError as exc:
        raise HardeningError("Resolved output path escapes staging root") from exc
    return resolved


def make_private_tempdir(parent: Path, prefix: str = ".work_") -> Path:
    """Create a 0700 owner-only temporary directory inside parent."""
    parent.mkdir(parents=True, exist_ok=True)
    d = Path(tempfile.mkdtemp(prefix=prefix, dir=str(parent)))
    os.chmod(d, 0o700)
    return d


def _parse_fps(rate_str: str) -> float:
    if not rate_str or rate_str == "0/0":
        return 0.0
    if "/" in rate_str:
        num, den = rate_str.split("/", 1)
        try:
            d = float(den)
            return float(num) / d if d > 0 else 0.0
        except ValueError:
            return 0.0
    try:
        return float(rate_str)
    except ValueError:
        return 0.0


def validate_and_strip_upload(
    upload_path: Path,
    work_dir: Path,
    *,
    ffmpeg: str,
    ffprobe: str,
    keep_audio: bool = False,
    max_bytes: int = DEFAULT_MAX_UPLOAD_BYTES,
    max_duration_s: float = DEFAULT_MAX_DURATION_S,
    max_width: int = DEFAULT_MAX_WIDTH,
    max_height: int = DEFAULT_MAX_HEIGHT,
    max_frames: int = DEFAULT_MAX_FRAMES,
    timeout_s: float = 120.0,
) -> tuple[Path, str]:
    """Validate an untrusted uploaded video/image and strip all metadata + unwanted streams.

    Returns (sanitized_mp4_path_in_work_dir, neutral_upload_id).
    """
    if not upload_path.exists() or not upload_path.is_file():
        raise HardeningError("Uploaded file does not exist or is not a regular file")
    ext = upload_path.suffix.lower()
    if ext not in ALLOWED_UPLOAD_EXTS:
        raise HardeningError(f"Disallowed upload extension {ext!r}")

    size = upload_path.stat().st_size
    if size <= 0:
        raise HardeningError("Uploaded file is empty")
    if size > max_bytes:
        raise HardeningError(f"Upload exceeds size limit ({size} > {max_bytes} bytes)")

    # Probe strictly with file protocol only, argument list (no shell), and timeout
    probe_cmd = [
        ffprobe, "-v", "error",
        "-protocol_whitelist", "file",
        "-show_format", "-show_streams", "-of", "json",
        str(upload_path),
    ]
    try:
        p = subprocess.run(probe_cmd, capture_output=True, text=True, timeout=30.0, check=False)
    except subprocess.TimeoutExpired as exc:
        raise HardeningError("ffprobe timed out inspecting uploaded file") from exc
    if p.returncode != 0:
        raise HardeningError("ffprobe rejected uploaded file (corrupt, unsupported, or external ref)")

    try:
        info = json.loads(p.stdout)
    except ValueError as exc:
        raise HardeningError("ffprobe returned invalid JSON") from exc

    fmt = info.get("format") or {}
    fmt_names = {f.strip().lower() for f in str(fmt.get("format_name") or "").split(",") if f.strip()}
    if not fmt_names or fmt_names.intersection(FORBIDDEN_FORMATS):
        raise HardeningError(f"Disallowed container/playlist format: {sorted(fmt_names)}")

    streams = info.get("streams") or []
    vstreams = [s for s in streams if s.get("codec_type") == "video"]
    if not vstreams:
        raise HardeningError("Uploaded file has no video stream")
    vs = vstreams[0]
    w = int(vs.get("width") or 0)
    h = int(vs.get("height") or 0)
    if w <= 0 or h <= 0 or w > max_width or h > max_height:
        raise HardeningError(f"Upload resolution {w}x{h} outside allowed limit {max_width}x{max_height}")

    dur_raw = fmt.get("duration") or vs.get("duration") or "0"
    try:
        dur = float(dur_raw)
    except ValueError:
        dur = 0.0
    if dur > max_duration_s:
        raise HardeningError(f"Upload duration {dur:.1f}s exceeds limit {max_duration_s:.1f}s")

    nb_frames_raw = vs.get("nb_frames")
    est_frames = 0
    if nb_frames_raw and str(nb_frames_raw).isdigit():
        est_frames = int(nb_frames_raw)
    elif dur > 0:
        fps = _parse_fps(str(vs.get("avg_frame_rate") or vs.get("r_frame_rate") or ""))
        if fps > 0:
            est_frames = int(round(dur * fps))
    if est_frames > max_frames:
        raise HardeningError(f"Upload frame count {est_frames} exceeds limit {max_frames}")

    upload_id = content_hash_id(upload_path, "upload")
    out_file = safe_output_path(work_dir, f"{upload_id}.mp4")

    # Re-mux / transcode strictly video stream (plus audio ONLY if keep_audio=True),
    # stripping all metadata (GPS, device, author, dates, comments), chapters,
    # subtitles, and attached data streams.
    cmd = [
        ffmpeg, "-v", "error", "-nostdin", "-y",
        "-protocol_whitelist", "file",
        "-i", str(upload_path),
        "-map", "0:v:0",
    ]
    if keep_audio:
        cmd += ["-map", "0:a:0?", "-c:a", "aac"]
    else:
        cmd += ["-an"]
    cmd += [
        "-sn", "-dn",
        "-map_metadata", "-1",
        "-map_chapters", "-1",
        "-fflags", "+bitexact",
        "-flags:v", "+bitexact",
        "-c:v", "libx264", "-preset", "fast", "-crf", "16", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart",
        str(out_file),
    ]
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout_s, check=False)
    except subprocess.TimeoutExpired as exc:
        raise HardeningError("ffmpeg timed out stripping metadata from uploaded file") from exc
    if r.returncode != 0 or not out_file.is_file():
        raise HardeningError("ffmpeg failed to sanitize uploaded file")
    return out_file, upload_id
