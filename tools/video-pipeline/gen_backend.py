#!/usr/bin/env python3
"""Optional loopback-only local generation backend adapter for Pose Builder.

Off by default. Connects strictly to verified loopback addresses (parsed + DNS-resolved),
ignoring proxy env vars and rejecting HTTP redirects. Never downloads models and never
disguises CPU remixing as generative video.
"""

from __future__ import annotations

import json
import urllib.error
from typing import Any

from clip_hardening import HardeningError, loopback_request, validate_loopback_resolved

DEFAULT_GEN_URL = "http://127.0.0.1:8188"


def probe_backend(url: str = DEFAULT_GEN_URL, *, enabled: bool = False, timeout: float = 2.0) -> dict[str, Any]:
    """Check whether a user-run local generation server is reachable on loopback."""
    if not enabled:
        return {
            "enabled": False,
            "available": False,
            "url": url,
            "kind": "none",
            "message": "Local generation backend is off (CPU remix engine active).",
        }

    try:
        base = validate_loopback_resolved(url)
    except (ValueError, HardeningError) as exc:
        return {
            "enabled": True,
            "available": False,
            "url": url,
            "kind": "none",
            "message": f"Rejected generation backend URL: {exc}",
        }

    probes = [
        ("comfyui", f"{base}/system_stats"),
        ("generic", f"{base}/health"),
        ("generic", f"{base}/v1/models"),
    ]
    last_err = ""
    for kind, endpoint in probes:
        try:
            status, raw = loopback_request(endpoint, method="GET", timeout=timeout, max_bytes=4096)
            if 200 <= status < 300:
                body = raw.decode("utf-8", "replace")
                detail = ""
                try:
                    parsed = json.loads(body)
                    if isinstance(parsed, dict) and "system" in parsed:
                        detail = " (ComfyUI)"
                except ValueError:
                    pass
                return {
                    "enabled": True,
                    "available": True,
                    "url": base,
                    "kind": kind,
                    "message": f"Local generation backend reachable at {base}{detail}.",
                }
        except (urllib.error.URLError, HardeningError, TimeoutError, OSError) as exc:
            last_err = str(exc)

    return {
        "enabled": True,
        "available": False,
        "url": base,
        "kind": "none",
        "message": (
            f"No local generation server responding at {base} ({last_err or 'connection refused'}). "
            "Falling back to deterministic CPU remixing (remixing is not generative video)."
        ),
    }


if __name__ == "__main__":
    import argparse
    ap = argparse.ArgumentParser(description="Probe optional loopback generation backend.")
    ap.add_argument("--url", default=DEFAULT_GEN_URL)
    ap.add_argument("--enabled", action="store_true")
    ap.add_argument("--timeout", type=float, default=2.0)
    args = ap.parse_args()
    print(json.dumps(probe_backend(args.url, enabled=args.enabled, timeout=args.timeout)))
