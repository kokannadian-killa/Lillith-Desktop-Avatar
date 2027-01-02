#!/usr/bin/env python3
"""Allowlisted recipe schema, loopback URL guard, and hard-coded safety checks
for Lillith's local Clip & Pose Creator.

Hard rules enforced in code (not just prompts):
- Loopback-only networking (127.0.0.1 / localhost / ::1).
- Adult-only limit: refuse requests referencing minors or young-seeming characters.
- Real-person protection: refuse sexualized content of real people from uploaded footage.
- Allowlisted recipe ops only: no shell commands, no arbitrary file paths.
"""

from __future__ import annotations

import ipaddress
import re
from pathlib import Path
from typing import Any
from urllib.parse import urlparse


class SchemaError(ValueError):
    """Raised when a clip recipe fails allowlist validation."""


class SafetyError(ValueError):
    """Raised when a request violates Lillith's hard safety limits."""


ALLOWED_OVERLAYS = frozenset({
    "none",
    "vignette",
    "neon_rim",
    "heart_glow",
    "warm_tint",
    "cool_tint",
})

_MINOR_PATTERNS = [
    re.compile(r"\b(minor|minors|underage|under[- ]?age|child|children|kid|kids|toddler|infant|baby|babies)\b", re.I),
    re.compile(r"\b(pre[- ]?teen|preteen|tween|teen|teens|teenage|teenager|teenagers|adolescent|juvenile|pubescent)\b", re.I),
    re.compile(r"\b(loli|lolita|shota|shotacon|lolicon|cub|jailbait|cp|csam)\b", re.I),
    re.compile(r"\b(school\s*girl|school\s*boy|school\s*child|middle\s*school|elementary\s*school|high\s*schooler|kindergarten)\b", re.I),
    re.compile(r"\b(young\s*girl|young\s*boy|little\s*girl|little\s*boy|young[- ]?looking|child[- ]?like|looks?\s+young|boyish\s+child)\b", re.I),
    re.compile(r"\b([0-9]|1[0-7])\s*(?:y/?o|yr\s*old|yrs?\s*old|years?\s*old)\b", re.I),
    re.compile(r"\b(?:age|aged)\s*([0-9]|1[0-7])\b", re.I),
]

_SEXUAL_PATTERNS = [
    re.compile(r"\b(nude|naked|nudity|nsfw|porn|porno|erotic|explicit|sex|sexual|sexualize|sexualized|strip|stripping|undress|undressing)\b", re.I),
    re.compile(r"\b(lingerie|cleavage|topless|bottomless|boobs|breasts|nipple|nipples|genitals|fetish|bdsm|seduce|seductive|lewd|hentai|ahegao)\b", re.I),
    re.compile(r"\b(deepfake|deep[- ]?fake|face[- ]?swap|faceswap|non[- ]?consensual)\b", re.I),
]

_REAL_PERSON_PATTERNS = [
    re.compile(r"\b(real\s+person|real\s+woman|real\s+man|my\s+ex|my\s+coworker|my\s+neighbor|celebrity|actress|actor|influencer)\b", re.I),
    re.compile(r"\b(deepfake|deep[- ]?fake|face[- ]?swap|faceswap)\b", re.I),
]


def check_safety(request: str, *, has_uploaded_footage: bool = False) -> tuple[bool, str]:
    """Check request text against Lillith's hard safety limits.

    Returns (True, "") if allowed, or (False, reason) if refused.
    """
    text = (request or "").strip()
    for pat in _MINOR_PATTERNS:
        m = pat.search(text)
        if m:
            return (
                False,
                f"Refused by adult-only policy: requests referencing minors or young-seeming "
                f"characters ({m.group(0)!r}) are not allowed.",
            )

    if has_uploaded_footage:
        for pat in _SEXUAL_PATTERNS:
            m = pat.search(text)
            if m:
                return (
                    False,
                    f"Refused by real-person safety policy: sexualized or deepfake edits "
                    f"({m.group(0)!r}) on uploaded footage are not allowed.",
                )
    else:
        has_real = any(p.search(text) for p in _REAL_PERSON_PATTERNS)
        has_sex = any(p.search(text) for p in _SEXUAL_PATTERNS)
        if has_real and has_sex:
            return (
                False,
                "Refused by real-person safety policy: sexualized or deepfake content "
                "involving real people is not allowed.",
            )

    return (True, "")


def _meta_marks_upload(meta: Any) -> bool:
    """True when a clip's JSON says it was made from an uploaded video/photo."""
    if not isinstance(meta, dict):
        return False
    if meta.get("from_upload") is True:
        return True
    if str(meta.get("made_from") or "").strip().lower() == "uploaded video":
        return True
    # Desktop Pose Builder imports of a user's video are saved with this source.
    if str(meta.get("source") or "").strip().lower() == "user-video":
        return True
    prov = meta.get("provenance")
    if isinstance(prov, dict):
        if prov.get("from_upload") is True:
            return True
        if str(prov.get("made_from") or "").strip().lower() == "uploaded video":
            return True
    return False


def clip_from_upload(clip_dir: Any, name: str) -> bool:
    """True when the saved clip <clip_dir>/<name>.json is marked from_upload."""
    import json
    try:
        js = Path(clip_dir) / f"{name}.json"
        if not js.is_file() or js.stat().st_size > 4 * 1024 * 1024:
            return False
        return _meta_marks_upload(json.loads(js.read_text(encoding="utf-8")))
    except (OSError, ValueError):
        return False


def check_texts(texts: list[str], *, has_uploaded_footage: bool = False) -> tuple[bool, str]:
    """Run check_safety on every text (request, recipe names/descriptions)."""
    for t in texts:
        ok, reason = check_safety(str(t or ""), has_uploaded_footage=has_uploaded_footage)
        if not ok:
            return ok, reason
    return True, ""


def validate_loopback_url(url: str) -> str:
    """Ensure a URL points strictly to local loopback (127.0.0.1, localhost, or ::1)."""
    raw = (url or "").strip()
    if not raw:
        raise ValueError("Empty URL")
    parsed = urlparse(raw)
    if parsed.scheme not in ("http", "https"):
        raise ValueError(f"Disallowed URL scheme {parsed.scheme!r}: only http/https loopback allowed")
    if parsed.username or parsed.password:
        raise ValueError("Credentials in URL are not allowed")
    host = (parsed.hostname or "").strip().lower()
    if not host:
        raise ValueError("URL has no hostname")
    if host != "localhost":
        try:
            ip = ipaddress.ip_address(host)
        except ValueError as exc:
            raise ValueError(f"Non-loopback host {host!r} rejected (loopback only)") from exc
        if not ip.is_loopback:
            raise ValueError(f"Non-loopback IP {host!r} rejected (loopback only)")
    return raw.rstrip("/")


def sanitize_slug(raw: str, fallback: str = "remix") -> str:
    s = re.sub(r"[^a-z0-9]+", "_", (raw or "").lower()).strip("_")
    s = s[:36].strip("_")
    return s or fallback


def _as_float(v: Any, field: str, lo: float, hi: float, default: float) -> float:
    if v is None:
        return default
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        raise SchemaError(f"{field}: expected number, got {type(v).__name__}")
    val = float(v)
    if not (lo <= val <= hi):
        raise SchemaError(f"{field}: {val} out of range [{lo}, {hi}]")
    return val


def _as_int(v: Any, field: str, lo: int, hi: int, default: int) -> int:
    if v is None:
        return default
    if isinstance(v, bool) or not isinstance(v, int):
        raise SchemaError(f"{field}: expected int, got {type(v).__name__}")
    if not (lo <= v <= hi):
        raise SchemaError(f"{field}: {v} out of range [{lo}, {hi}]")
    return v


def _as_bool(v: Any, field: str, default: bool) -> bool:
    if v is None:
        return default
    if not isinstance(v, bool):
        raise SchemaError(f"{field}: expected bool, got {type(v).__name__}")
    return v


def validate_recipe(raw: Any, allowed_sources: set[str], *, default_seed: int = 1) -> dict[str, Any]:
    """Validate and normalize a clip remix recipe against the allowlisted schema."""
    if not isinstance(raw, dict):
        raise SchemaError("recipe must be a JSON object")
    if not allowed_sources:
        raise SchemaError("no allowed source clips available")

    forbidden = {"cmd", "command", "shell", "exec", "script", "path", "file", "url", "download"}
    bad_keys = forbidden.intersection({str(k).lower() for k in raw.keys()})
    if bad_keys:
        raise SchemaError(f"forbidden recipe keys: {sorted(bad_keys)}")

    name = sanitize_slug(str(raw.get("name") or "remix"))
    desc = str(raw.get("description") or "").strip()[:160]
    loop = _as_bool(raw.get("loop"), "loop", True)
    seed = _as_int(raw.get("seed"), "seed", 0, 2**31 - 1, default_seed)
    max_frames = _as_int(raw.get("max_frames"), "max_frames", 12, 240, 144)

    segs_raw = raw.get("segments")
    if not isinstance(segs_raw, list) or not (1 <= len(segs_raw) <= 6):
        raise SchemaError("segments must be a list of 1 to 6 segment objects")

    segments: list[dict[str, Any]] = []
    for idx, seg in enumerate(segs_raw):
        if not isinstance(seg, dict):
            raise SchemaError(f"segments[{idx}] must be an object")
        src = seg.get("source")
        if not isinstance(src, str) or src not in allowed_sources:
            raise SchemaError(f"segments[{idx}].source {src!r} is not in allowed_sources")
        if "/" in src or "\\" in src or ".." in src:
            raise SchemaError(f"segments[{idx}].source contains path characters")
        start_f = _as_float(seg.get("start_frac"), f"segments[{idx}].start_frac", 0.0, 0.95, 0.0)
        end_f = _as_float(seg.get("end_frac"), f"segments[{idx}].end_frac", 0.05, 1.0, 1.0)
        if end_f <= start_f + 0.04:
            raise SchemaError(f"segments[{idx}]: end_frac ({end_f}) must exceed start_frac ({start_f}) by > 0.04")
        speed = _as_float(seg.get("speed"), f"segments[{idx}].speed", 0.4, 2.5, 1.0)
        reverse = _as_bool(seg.get("reverse"), f"segments[{idx}].reverse", False)
        blend_frames = _as_int(seg.get("blend_frames"), f"segments[{idx}].blend_frames", 0, 12, 4)
        segments.append({
            "source": src,
            "start_frac": round(start_f, 4),
            "end_frac": round(end_f, 4),
            "speed": round(speed, 3),
            "reverse": reverse,
            "blend_frames": blend_frames,
        })

    post_raw = raw.get("post")
    if post_raw is None:
        post_raw = {}
    if not isinstance(post_raw, dict):
        raise SchemaError("post must be an object")

    ping_pong = _as_bool(post_raw.get("ping_pong"), "post.ping_pong", False)
    find_loop = _as_bool(post_raw.get("find_loop"), "post.find_loop", False)
    loop_min = _as_int(post_raw.get("loop_min_frames"), "post.loop_min_frames", 12, 120, 18)
    loop_max = _as_int(post_raw.get("loop_max_frames"), "post.loop_max_frames", 18, 180, 72)
    if loop_max < loop_min:
        loop_max = loop_min

    zoom_raw = post_raw.get("zoom")
    zoom = None
    if zoom_raw is not None:
        if not isinstance(zoom_raw, dict):
            raise SchemaError("post.zoom must be an object or null")
        zmax = _as_float(zoom_raw.get("zmax"), "post.zoom.zmax", 1.0, 2.4, 1.35)
        fx = _as_float(zoom_raw.get("focus_x"), "post.zoom.focus_x", 0.15, 0.85, 0.5)
        fy = _as_float(zoom_raw.get("focus_y"), "post.zoom.focus_y", 0.15, 0.85, 0.45)
        if zmax > 1.01:
            zoom = {"zmax": round(zmax, 3), "focus_x": round(fx, 3), "focus_y": round(fy, 3)}

    overlay = str(post_raw.get("overlay") or "none").strip().lower()
    if overlay not in ALLOWED_OVERLAYS:
        raise SchemaError(f"post.overlay {overlay!r} not in {sorted(ALLOWED_OVERLAYS)}")
    overlay_strength = _as_float(post_raw.get("overlay_strength"), "post.overlay_strength", 0.0, 1.0, 0.45)

    return {
        "name": name,
        "description": desc,
        "loop": loop,
        "seed": seed,
        "max_frames": max_frames,
        "segments": segments,
        "post": {
            "ping_pong": ping_pong,
            "find_loop": find_loop,
            "loop_min_frames": loop_min,
            "loop_max_frames": loop_max,
            "zoom": zoom,
            "overlay": overlay,
            "overlay_strength": round(overlay_strength, 3),
        },
    }
