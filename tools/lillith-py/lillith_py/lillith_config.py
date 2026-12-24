"""Read Lillith's own config.toml (owned by the Rust app) - read-only.

Location (same rules as crates/lillith-core/src/config.rs):
    $LILLITH_CONFIG (override, tests) else
    $XDG_CONFIG_HOME/lillith/config.toml else ~/.config/lillith/config.toml

Tables used by lillith-py (all optional; the Rust Config ignores unknown tables):

    [llm]              endpoint, model, persona, api_key      (preferred)
    [chat]             endpoint, model, system_prompt, api_key (Rust chat bubble; fallback)
    [sidecar]          port (8765), workers (1, max 2), stall_minutes (5)
    [sidecar.attachments]  token_budget, ocr, vision, max_file_bytes, ...

Missing file / tables fall back to http://127.0.0.1:8080. A non-loopback
endpoint is always refused.
"""
from __future__ import annotations

import ipaddress
import os
import tomllib
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlparse

DEFAULT_ENDPOINT = "http://127.0.0.1:8080"
DEFAULT_MODEL = "local"
DEFAULT_PORT = 8765
MAX_WORKERS = 2
DEFAULT_PERSONA = ("You are a helper bot working for Lillith, Ko's local desktop companion. "
                   "Be concise and accurate.")
LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1", "[::1]"}


class NonLocalURLError(ValueError):
    """Raised when a URL would leave the machine."""


def _split_host_port(h: str):
    """Split a host or Host header into (host, port or None).

    Handles ``name``, ``name:port``, a bare IPv6 literal, ``[v6]`` and
    ``[v6]:port``. Returns None when the form is malformed.
    """
    if h.startswith("["):
        end = h.find("]")
        if end < 0:
            return None
        inner, rest = h[1:end], h[end + 1:]
        if ":" not in inner:
            return None
        if rest == "":
            return inner, None
        if rest.startswith(":") and rest[1:].isascii() and rest[1:].isdigit():
            return inner, rest[1:]
        return None
    if h.count(":") == 1:
        name, port = h.split(":")
        if not (port.isascii() and port.isdigit()):
            return None
        return name, port
    return h, None


def is_loopback_host(host) -> bool:
    """True only for "localhost" or a literal loopback IP address.

    Accepts an optional port (``127.0.0.1:8080``, ``[::1]:8765``) and
    bracketed IPv6. The host is parsed with :mod:`ipaddress`, so names that
    merely start with "127." (``127.attacker.example``) are refused, as are
    empty or malformed hosts, 0.0.0.0 and IPv4-mapped addresses.
    """
    if not isinstance(host, str):
        return False
    h = host.strip().lower()
    if not h or any(c.isspace() for c in h):
        return False
    parts = _split_host_port(h)
    if parts is None:
        return False
    name, port = parts
    if port is not None and not 0 <= int(port) <= 65535:
        return False
    if name == "localhost":
        return True
    if "%" in name:
        return False
    try:
        ip = ipaddress.ip_address(name)
    except ValueError:
        return False
    if isinstance(ip, ipaddress.IPv6Address) and ip.ipv4_mapped is not None:
        return False
    return ip.is_loopback


def assert_loopback(url: str) -> str:
    p = urlparse(url)
    if p.scheme not in ("http", "https"):
        raise NonLocalURLError(f"unsupported scheme in {url!r}")
    host = (p.hostname or "").lower()
    try:
        bad_port = False
        port = p.port
        if port is not None and not 0 <= port <= 65535:
            bad_port = True
    except ValueError:
        bad_port = True
    ok = not bad_port and (host == "localhost" or is_loopback_host(host))
    if not ok:
        raise NonLocalURLError(f"refusing non-loopback host {host!r} (Lillith is local-only)")
    return url


def config_path() -> Path:
    env = os.environ.get("LILLITH_CONFIG")
    if env:
        return Path(env).expanduser()
    base = os.environ.get("XDG_CONFIG_HOME") or str(Path.home() / ".config")
    return Path(base) / "lillith" / "config.toml"


def data_dir() -> Path:
    """Same as the Rust data_dir(): $XDG_DATA_HOME/lillith else ~/.local/share/lillith.
    $LILLITH_HOME overrides (tests / portable installs)."""
    env = os.environ.get("LILLITH_HOME")
    if env:
        return Path(env).expanduser()
    base = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local/share")
    return Path(base) / "lillith"


def load_toml(path: Path | None = None) -> dict:
    p = Path(path) if path else config_path()
    if not p.is_file():
        return {}
    with open(p, "rb") as f:
        return tomllib.load(f)


@dataclass
class LLMSettings:
    endpoint: str = DEFAULT_ENDPOINT
    model: str = DEFAULT_MODEL
    persona: str = DEFAULT_PERSONA
    api_key: str = ""
    source: str = "default"


def llm_settings(cfg: dict | None = None) -> LLMSettings:
    cfg = load_toml() if cfg is None else cfg
    s = LLMSettings()
    chat = cfg.get("chat") if isinstance(cfg.get("chat"), dict) else {}
    llm = cfg.get("llm") if isinstance(cfg.get("llm"), dict) else {}
    if chat:
        s.endpoint = str(chat.get("endpoint") or s.endpoint)
        s.model = str(chat.get("model") or s.model)
        s.persona = str(chat.get("system_prompt") or s.persona)
        s.api_key = str(chat.get("api_key") or "")
        s.source = "[chat]"
    if llm:
        s.endpoint = str(llm.get("endpoint") or s.endpoint)
        s.model = str(llm.get("model") or s.model)
        s.persona = str(llm.get("persona") or s.persona)
        s.api_key = str(llm.get("api_key") or s.api_key)
        s.source = "[llm]"
    assert_loopback(s.endpoint)
    return s


@dataclass
class SidecarSettings:
    port: int = DEFAULT_PORT
    workers: int = 1
    stall_minutes: float = 5.0
    attachments: dict = None


def sidecar_settings(cfg: dict | None = None) -> SidecarSettings:
    cfg = load_toml() if cfg is None else cfg
    sc = cfg.get("sidecar") if isinstance(cfg.get("sidecar"), dict) else {}
    port = int(sc.get("port", DEFAULT_PORT))
    if not 1 <= port <= 65535:
        raise ValueError(f"[sidecar] port out of range: {port}")
    workers = max(1, min(int(sc.get("workers", 1)), MAX_WORKERS))
    stall = float(sc.get("stall_minutes", 5.0))
    if stall <= 0:
        raise ValueError("[sidecar] stall_minutes must be > 0")
    att = sc.get("attachments") if isinstance(sc.get("attachments"), dict) else {}
    return SidecarSettings(port=port, workers=workers, stall_minutes=stall, attachments=dict(att))
