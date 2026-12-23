"""
Lillith Persistent Memory System
SQLite-backed: profile, preferences, mood, events, conversation, long-term facts
"""

from __future__ import annotations
import sqlite3
import json
import time
import re
from pathlib import Path
from datetime import datetime
from typing import Any, Dict, List, Optional

APP_DIR = Path(__file__).resolve().parent.parent
DB_PATH = APP_DIR / "data" / "lillith_memory.db"


class Memory:
    def __init__(self, db_path: Path = DB_PATH):
        self.db_path = db_path
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._init_db()

    def _connect(self):
        conn = sqlite3.connect(str(self.db_path))
        conn.row_factory = sqlite3.Row
        return conn

    def _init_db(self):
        with self._connect() as conn:
            c = conn.cursor()
            c.execute("""
                CREATE TABLE IF NOT EXISTS profile (
                    key TEXT PRIMARY KEY,
                    value TEXT,
                    updated_at REAL
                )
            """)
            c.execute("""
                CREATE TABLE IF NOT EXISTS mood_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    mood TEXT,
                    strength REAL,
                    reason TEXT,
                    ts REAL
                )
            """)
            c.execute("""
                CREATE TABLE IF NOT EXISTS events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    kind TEXT,
                    content TEXT,
                    meta TEXT,
                    ts REAL
                )
            """)
            c.execute("""
                CREATE TABLE IF NOT EXISTS conversation (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    role TEXT,
                    content TEXT,
                    ts REAL
                )
            """)
            c.execute("""
                CREATE TABLE IF NOT EXISTS preferences (
                    key TEXT PRIMARY KEY,
                    value TEXT,
                    updated_at REAL
                )
            """)
            c.execute("""
                CREATE TABLE IF NOT EXISTS facts (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    fact TEXT UNIQUE,
                    source TEXT,
                    ts REAL
                )
            """)
            conn.commit()

            if self.get_profile("user_name") is None:
                self.set_profile("user_name", "Master")
            if self.get_profile("assistant_name") is None:
                self.set_profile("assistant_name", "Lillith")
            if self.get_profile("first_met") is None:
                self.set_profile("first_met", datetime.now().isoformat())

    # ── Profile ──────────────────────────────────────────────────────────────
    def set_profile(self, key: str, value: Any):
        with self._connect() as conn:
            conn.execute(
                "INSERT OR REPLACE INTO profile (key, value, updated_at) VALUES (?, ?, ?)",
                (key, json.dumps(value), time.time())
            )
            conn.commit()

    def get_profile(self, key: str, default=None):
        with self._connect() as conn:
            row = conn.execute("SELECT value FROM profile WHERE key = ?", (key,)).fetchone()
            if row is None:
                return default
            try:
                return json.loads(row["value"])
            except Exception:
                return row["value"]

    def get_user_name(self) -> str:
        return str(self.get_profile("user_name", "Master"))

    def set_user_name(self, name: str):
        self.set_profile("user_name", name)
        self.add_event("name_change", f"User name set to {name}")
        self.add_fact(f"User's name is {name}", source="command")

    # ── Preferences ──────────────────────────────────────────────────────────
    def set_pref(self, key: str, value: Any):
        with self._connect() as conn:
            conn.execute(
                "INSERT OR REPLACE INTO preferences (key, value, updated_at) VALUES (?, ?, ?)",
                (key, json.dumps(value), time.time())
            )
            conn.commit()

    def get_pref(self, key: str, default=None):
        with self._connect() as conn:
            row = conn.execute("SELECT value FROM preferences WHERE key = ?", (key,)).fetchone()
            if row is None:
                return default
            try:
                return json.loads(row["value"])
            except Exception:
                return row["value"]

    # ── Mood ─────────────────────────────────────────────────────────────────
    def log_mood(self, mood: str, strength: float = 0.7, reason: str = ""):
        with self._connect() as conn:
            conn.execute(
                "INSERT INTO mood_history (mood, strength, reason, ts) VALUES (?, ?, ?, ?)",
                (mood, strength, reason, time.time())
            )
            conn.commit()

    def recent_moods(self, limit: int = 20) -> List[Dict]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT mood, strength, reason, ts FROM mood_history ORDER BY ts DESC LIMIT ?",
                (limit,)
            ).fetchall()
            return [dict(r) for r in rows]

    # ── Events ───────────────────────────────────────────────────────────────
    def add_event(self, kind: str, content: str, meta: Optional[Dict] = None):
        with self._connect() as conn:
            conn.execute(
                "INSERT INTO events (kind, content, meta, ts) VALUES (?, ?, ?, ?)",
                (kind, content, json.dumps(meta or {}), time.time())
            )
            conn.commit()

    def recent_events(self, limit: int = 30, kind: Optional[str] = None) -> List[Dict]:
        with self._connect() as conn:
            if kind:
                rows = conn.execute(
                    "SELECT kind, content, meta, ts FROM events WHERE kind = ? ORDER BY ts DESC LIMIT ?",
                    (kind, limit)
                ).fetchall()
            else:
                rows = conn.execute(
                    "SELECT kind, content, meta, ts FROM events ORDER BY ts DESC LIMIT ?",
                    (limit,)
                ).fetchall()
            return [dict(r) for r in rows]

    # ── Conversation ─────────────────────────────────────────────────────────
    def add_message(self, role: str, content: str):
        with self._connect() as conn:
            conn.execute(
                "INSERT INTO conversation (role, content, ts) VALUES (?, ?, ?)",
                (role, content, time.time())
            )
            conn.commit()
        # Light fact extraction on user messages
        if role == "user":
            self._extract_facts(content)

    def recent_conversation(self, limit: int = 12) -> List[Dict]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT role, content, ts FROM conversation ORDER BY ts DESC LIMIT ?",
                (limit,)
            ).fetchall()
            return list(reversed([dict(r) for r in rows]))

    def clear_conversation(self):
        with self._connect() as conn:
            conn.execute("DELETE FROM conversation")
            conn.commit()

    # ── Long-term Facts ──────────────────────────────────────────────────────
    def add_fact(self, fact: str, source: str = "chat"):
        fact = fact.strip()
        if len(fact) < 4 or len(fact) > 200:
            return
        with self._connect() as conn:
            try:
                conn.execute(
                    "INSERT OR IGNORE INTO facts (fact, source, ts) VALUES (?, ?, ?)",
                    (fact, source, time.time())
                )
                conn.commit()
            except Exception:
                pass

    def recent_facts(self, limit: int = 15) -> List[str]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT fact FROM facts ORDER BY ts DESC LIMIT ?", (limit,)
            ).fetchall()
            return [r["fact"] for r in rows]

    def _extract_facts(self, text: str):
        """Very lightweight pattern-based fact extraction."""
        t = text.strip()
        patterns = [
            (r"(?:my name is|i'm called|call me)\s+([A-Z][a-zA-Z\-']{1,30})", "User's name is {}"),
            (r"(?:i (?:work|work as|am a[n]?))\s+(.{3,40})", "User works as/is {}"),
            (r"(?:i live in|i'm from)\s+(.{2,40})", "User is from/lives in {}"),
            (r"(?:i like|i love|i enjoy)\s+(.{2,50})", "User likes {}"),
            (r"(?:i hate|i dislike|i can't stand)\s+(.{2,50})", "User dislikes {}"),
            (r"(?:my birthday is|i was born on)\s+(.{2,30})", "User birthday: {}"),
            (r"(?:i prefer|i'd rather)\s+(.{2,50})", "User prefers {}"),
            (r"(?:my favorite|favourite)\s+(.{2,40})", "User's favorite: {}"),
            (r"(?:i'm (?:learning|studying))\s+(.{2,40})", "User is learning/studying {}"),
            (r"(?:call me|address me as)\s+(.{2,30})", "User wants to be called {}"),
            (r"(?:i use|i'm on|my distro is)\s+(arch|garuda|ubuntu|fedora|debian|nixos|gentoo|windows|mac)", "User uses {}"),
        ]
        for pat, template in patterns:
            m = re.search(pat, t, re.IGNORECASE)
            if m:
                self.add_fact(template.format(m.group(1).strip()), source="extract")

    # ── Context Summary ──────────────────────────────────────────────────────

    def note_interaction(self, kind: str = "chat"):
        """Track last interaction time for proactive logic."""
        self.set_profile("last_interaction_ts", time.time())
        self.set_profile("last_interaction_kind", kind)

    def seconds_since_interaction(self) -> float:
        ts = self.get_profile("last_interaction_ts")
        if not ts:
            return 99999.0
        try:
            return time.time() - float(ts)
        except Exception:
            return 99999.0

    def session_count(self) -> int:
        n = self.get_profile("session_count", 0)
        try:
            return int(n)
        except Exception:
            return 0

    def bump_session(self):
        n = self.session_count() + 1
        self.set_profile("session_count", n)
        return n


    def get_warmth(self) -> float:
        """Relationship warmth 0.0–1.0."""
        v = self.get_profile("warmth", 0.45)
        try:
            return max(0.0, min(1.0, float(v)))
        except Exception:
            return 0.45

    def add_warmth(self, delta: float, reason: str = ""):
        w = self.get_warmth() + delta
        w = max(0.0, min(1.0, w))
        self.set_profile("warmth", w)
        if reason:
            self.add_event("warmth", f"{delta:+.2f} -> {w:.2f} ({reason})")
        return w


    def tick_emotional(self):
        """Daily-ish emotional continuity: mild warmth drift + mood echo."""
        import time as _t
        last = self.get_profile("last_emotional_tick")
        now = _t.time()
        if last and now - float(last) < 3600:  # at most once per hour
            return
        self.set_profile("last_emotional_tick", now)

        warmth = self.get_warmth()
        # Very slow natural drift toward neutral if ignored
        since = self.seconds_since_interaction()
        if since > 86400:  # > 1 day
            warmth = max(0.2, warmth - 0.04)
        elif since > 3600 * 6:
            warmth = max(0.25, warmth - 0.015)
        self.set_profile("warmth", max(0.0, min(1.0, warmth)))

        # Persist last known mood label for continuity
        moods = self.recent_moods(1)
        if moods:
            self.set_profile("last_mood", moods[0]["mood"])

    def preferred_greeting_style(self) -> str:
        w = self.get_warmth()
        if w > 0.75:
            return "affectionate"
        if w > 0.5:
            return "warm"
        if w < 0.3:
            return "reserved"
        return "neutral"

    def build_context_summary(self) -> str:
        name = self.get_user_name()
        first_met = self.get_profile("first_met", "unknown")
        moods = self.recent_moods(5)
        events = self.recent_events(6)
        facts = self.recent_facts(10)
        prefs = {}
        with self._connect() as conn:
            rows = conn.execute("SELECT key, value FROM preferences").fetchall()
            for r in rows:
                try:
                    prefs[r["key"]] = json.loads(r["value"])
                except Exception:
                    prefs[r["key"]] = r["value"]

        lines = [
            f"User's name: {name}",
            f"First met: {first_met}",
            f"Relationship warmth: {self.get_warmth():.2f}",
            f"Greeting style: {self.preferred_greeting_style()}",
        ]
        if prefs:
            lines.append(f"Preferences: {json.dumps(prefs, ensure_ascii=False)}")
        if facts:
            lines.append("Known facts about user:")
            for f in facts:
                lines.append(f"  - {f}")
        if moods:
            lines.append("Recent moods: " + ", ".join(f"{m['mood']}({m['strength']:.1f})" for m in moods))
        if events:
            lines.append("Recent events:")
            for e in events[:5]:
                lines.append(f"  - [{e['kind']}] {e['content']}")
        return "\n".join(lines)
