"""Loopback checks parse the host as an IP address (no "127." prefix match).

Synthetic only: no network, no model.
"""
import pytest

from lillith_py.bots.api import _is_loopback_host
from lillith_py import lillith_config
from lillith_py.lillith_config import NonLocalURLError, assert_loopback


def is_loopback_host(h):
    # The shared helper when present; the old code had only assert_loopback.
    f = getattr(lillith_config, "is_loopback_host", None)
    if f is not None:
        return f(h)
    try:
        assert_loopback("http://" + h if not str(h).startswith("[") or h.endswith("]") else "http://" + h)
        return True
    except Exception:
        return False

GOOD_HOSTS = [
    "localhost",
    "LOCALHOST",
    "localhost:8765",
    "127.0.0.1",
    "127.0.0.1:8080",
    "127.0.0.2",
    "127.255.255.254:1",
    "::1",
    "[::1]",
    "[::1]:8765",
]

BAD_HOSTS = [
    "127.attacker.example",
    "127.attacker.example:8080",
    "127.0.0.1.evil.com",
    "localhost.evil.com",
    "localhost.",
    "",
    "   ",
    "[",
    "[::1",
    "[::1]x",
    "[::1]:abc",
    "127.0.0.1:abc",
    "127.0.0.1:",
    "127.0.0.1:99999",
    "::1:2:3:zz",
    "0.0.0.0",
    "0.0.0.0:8080",
    "::",
    "::ffff:8.8.8.8",
    "[::ffff:192.168.1.1]:80",
    "::ffff:127.0.0.1",
    "8.8.8.8",
    "example.com",
]

GOOD_URLS = [
    "http://127.0.0.1:8080",
    "http://localhost:8080/v1",
    "http://127.0.0.5:8080",
    "http://[::1]:8080",
]

BAD_URLS = [
    "http://127.attacker.example:8080",
    "http://127.0.0.1.evil.com:8080",
    "http://localhost.evil.com:8080",
    "http://0.0.0.0:8080",
    "http://[::ffff:8.8.8.8]:8080",
    "http://:8080",
    "http://127.0.0.1:abc",
    "ftp://127.0.0.1",
]


@pytest.mark.parametrize("h", GOOD_HOSTS)
def test_loopback_hosts_accepted(h):
    assert is_loopback_host(h)
    assert _is_loopback_host(h)


@pytest.mark.parametrize("h", BAD_HOSTS)
def test_non_loopback_hosts_refused(h):
    assert not is_loopback_host(h)
    assert not _is_loopback_host(h)


def test_missing_host_header_refused():
    assert not _is_loopback_host(None)


@pytest.mark.parametrize("u", GOOD_URLS)
def test_loopback_urls_accepted(u):
    assert assert_loopback(u) == u


@pytest.mark.parametrize("u", BAD_URLS)
def test_non_loopback_urls_refused(u):
    with pytest.raises(NonLocalURLError):
        assert_loopback(u)
