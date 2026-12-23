"""
Aether — Avatar Movement Learner
Machine-learning system that:
  1. Tracks which gestures get positive user feedback (click-through, longer sessions)
  2. Auto-generates movement variations by blending existing gestures
  3. Error-handling during runtime slowly expands the animation library
  4. Saves all learned movements to ~/.aether/learned_movements.json
  5. Promotes proven variations into the main animator gesture map

Architecture:
  ┌─────────────────────┐    ┌───────────────────────┐
  │  User interactions  │───▶│  InteractionTracker   │
  │  (clicks, hovers,   │    │  scores gestures by   │
  │   session length)   │    │  positive outcomes    │
  └─────────────────────┘    └──────────┬────────────┘
                                        │ top-scored gestures
                              ┌──────────▼────────────┐
                              │  VariationGenerator   │
                              │  blends params,       │
                              │  mutates timing/scale │
                              └──────────┬────────────┘
                                        │ new candidates
                              ┌──────────▼────────────┐
                              │  TrialRunner           │
                              │  plays candidate,     │
                              │  observes outcome     │
                              └──────────┬────────────┘
                                        │ confirmed
                              ┌──────────▼────────────┐
                              │  MovementLibrary       │
                              │  persists to disk,    │
                              │  injects into animator│
                              └───────────────────────┘
"""
from __future__ import annotations

import json
import math
import pathlib
import random
import threading
import time
from dataclasses import dataclass, field, asdict
from typing import Callable, Optional


LIBRARY_FILE  = pathlib.Path.home() / ".aether" / "learned_movements.json"
SCORES_FILE   = pathlib.Path.home() / ".aether" / "movement_scores.json"

MIN_PLAYS_BEFORE_PROMOTE = 4
PROMOTE_SCORE_THRESHOLD  = 0.65   # positive outcomes / total plays


# ── Data classes ──────────────────────────────────────────────────────────────

@dataclass
class GestureParams:
    """Parametric description of a gesture that can be mutated."""
    name:         str
    base_gesture: str             # which built-in gesture this was derived from
    scale_x:      float = 1.0    # horizontal stretch factor
    scale_y:      float = 1.0    # vertical stretch factor
    speed:        float = 1.0    # playback speed multiplier
    bounce_amp:   float = 1.0    # bounce amplitude multiplier
    tint_r:       int   = 0      # optional tint offset R
    tint_g:       int   = 0
    tint_b:       int   = 0
    mirror:       bool  = False  # flip horizontally
    extra_frames: int   = 0      # extra idle frames at end
    origin:       str   = "learned"

    def to_dict(self) -> dict:
        return asdict(self)

    @classmethod
    def from_dict(cls, d: dict) -> "GestureParams":
        return cls(**{k: v for k, v in d.items() if k in cls.__dataclass_fields__})


@dataclass
class GestureScore:
    name:          str
    plays:         int   = 0
    positives:     int   = 0
    last_played:   float = 0.0

    @property
    def score(self) -> float:
        if self.plays == 0:
            return 0.5   # neutral prior
        return self.positives / self.plays


# ── Movement Library ─────────────────────────────────────────────────────────

class MovementLibrary:
    """Persistent store of learned gesture parameters."""

    def __init__(self) -> None:
        self._gestures: dict[str, GestureParams] = {}
        self._lock = threading.Lock()
        self._load()

    def add(self, params: GestureParams) -> None:
        with self._lock:
            self._gestures[params.name] = params
        self._save()

    def get_all(self) -> list[GestureParams]:
        with self._lock:
            return list(self._gestures.values())

    def get(self, name: str) -> Optional[GestureParams]:
        return self._gestures.get(name)

    def count(self) -> int:
        return len(self._gestures)

    def _load(self) -> None:
        if LIBRARY_FILE.exists():
            try:
                data = json.loads(LIBRARY_FILE.read_text())
                for d in data:
                    p = GestureParams.from_dict(d)
                    self._gestures[p.name] = p
            except Exception:
                pass

    def _save(self) -> None:
        LIBRARY_FILE.parent.mkdir(parents=True, exist_ok=True)
        with self._lock:
            data = [g.to_dict() for g in self._gestures.values()]
        try:
            LIBRARY_FILE.write_text(json.dumps(data, indent=2))
        except Exception:
            pass


# ── Score Tracker ─────────────────────────────────────────────────────────────

class ScoreTracker:
    """Tracks play counts and positive outcomes per gesture."""

    def __init__(self) -> None:
        self._scores: dict[str, GestureScore] = {}
        self._lock = threading.Lock()
        self._load()

    def record_play(self, name: str) -> None:
        with self._lock:
            s = self._scores.setdefault(name, GestureScore(name))
            s.plays += 1
            s.last_played = time.time()
        self._save()

    def record_positive(self, name: str) -> None:
        with self._lock:
            s = self._scores.setdefault(name, GestureScore(name))
            s.positives += 1
        self._save()

    def get_top(self, n: int = 5) -> list[GestureScore]:
        with self._lock:
            scored = [s for s in self._scores.values() if s.plays >= 2]
        return sorted(scored, key=lambda s: s.score, reverse=True)[:n]

    def get_score(self, name: str) -> Optional[GestureScore]:
        return self._scores.get(name)

    def is_promotable(self, name: str) -> bool:
        s = self._scores.get(name)
        if not s:
            return False
        return s.plays >= MIN_PLAYS_BEFORE_PROMOTE and s.score >= PROMOTE_SCORE_THRESHOLD

    def _load(self) -> None:
        if SCORES_FILE.exists():
            try:
                data = json.loads(SCORES_FILE.read_text())
                for d in data:
                    s = GestureScore(**d)
                    self._scores[s.name] = s
            except Exception:
                pass

    def _save(self) -> None:
        SCORES_FILE.parent.mkdir(parents=True, exist_ok=True)
        with self._lock:
            data = [{"name": s.name, "plays": s.plays,
                     "positives": s.positives, "last_played": s.last_played}
                    for s in self._scores.values()]
        try:
            SCORES_FILE.write_text(json.dumps(data, indent=2))
        except Exception:
            pass


# ── Variation Generator ───────────────────────────────────────────────────────

MUTATION_INTENSITY = 0.25   # max ± fraction for numeric mutations

def generate_variation(base: GestureParams, generation: int = 1) -> GestureParams:
    """
    Create a new gesture by mutating an existing one.
    Higher generation → milder mutations (convergence).
    """
    mut = MUTATION_INTENSITY / max(generation, 1)

    def _mutate_float(v: float, low: float, high: float) -> float:
        return max(low, min(high, v + random.uniform(-mut, mut)))

    new_name = f"learned_{base.base_gesture}_{int(time.time()) % 100000}"
    return GestureParams(
        name=new_name,
        base_gesture=base.base_gesture,
        scale_x=_mutate_float(base.scale_x,   0.6, 1.8),
        scale_y=_mutate_float(base.scale_y,   0.6, 1.8),
        speed=_mutate_float(base.speed,        0.5, 2.0),
        bounce_amp=_mutate_float(base.bounce_amp, 0.3, 2.0),
        tint_r=max(-30, min(30, base.tint_r + random.randint(-10, 10))),
        tint_g=max(-30, min(30, base.tint_g + random.randint(-10, 10))),
        tint_b=max(-30, min(30, base.tint_b + random.randint(-10, 10))),
        mirror=base.mirror if random.random() > 0.1 else not base.mirror,
        extra_frames=max(0, base.extra_frames + random.randint(-2, 4)),
        origin="generated",
    )


def blend_gestures(a: GestureParams, b: GestureParams, t: float = 0.5) -> GestureParams:
    """Interpolate two gestures at ratio t (0=full a, 1=full b)."""
    new_name = f"blend_{a.base_gesture}_{b.base_gesture}_{int(time.time()) % 10000}"

    def _lerp(av, bv):
        return av + (bv - av) * t if isinstance(av, (int, float)) else av

    return GestureParams(
        name=new_name,
        base_gesture=a.base_gesture,
        scale_x=_lerp(a.scale_x, b.scale_x),
        scale_y=_lerp(a.scale_y, b.scale_y),
        speed=_lerp(a.speed, b.speed),
        bounce_amp=_lerp(a.bounce_amp, b.bounce_amp),
        tint_r=int(_lerp(a.tint_r, b.tint_r)),
        tint_g=int(_lerp(a.tint_g, b.tint_g)),
        tint_b=int(_lerp(a.tint_b, b.tint_b)),
        mirror=a.mirror,
        extra_frames=int(_lerp(a.extra_frames, b.extra_frames)),
        origin="blended",
    )


# ── Main Learner ──────────────────────────────────────────────────────────────

class MovementLearner:
    """
    Orchestrates the full learning loop.
    Attach to an AvatarWindow via `attach(avatar_win)`.
    """

    def __init__(self) -> None:
        self._library  = MovementLibrary()
        self._scores   = ScoreTracker()
        self._avatar   = None
        self._active   = True
        self._session_start = time.time()
        self._last_interaction = time.time()
        self._interactions = 0

        # Seed with canonical base gestures if library is empty
        if self._library.count() == 0:
            self._seed_base_gestures()

        # Start background learning loop
        self._bg_thread = threading.Thread(
            target=self._learning_loop, daemon=True
        )
        self._bg_thread.start()

    # ── Attachment ────────────────────────────────────────────────────────────

    def attach(self, avatar_win) -> None:
        """Attach to an AvatarWindow to intercept gesture events."""
        self._avatar = avatar_win

        # Wrap avatar's play_gesture to track plays
        original_play = avatar_win.play_gesture
        def _tracked_play(name: str, message: Optional[str] = None):
            self._scores.record_play(name)
            return original_play(name, message)
        avatar_win.play_gesture = _tracked_play

        # Expose positive feedback hook on the avatar
        avatar_win.record_positive_feedback = self.record_positive
        avatar_win.play_learned = self.play_learned_gesture

    # ── Feedback ──────────────────────────────────────────────────────────────

    def record_interaction(self) -> None:
        self._interactions += 1
        self._last_interaction = time.time()

    def record_positive(self, gesture_name: str) -> None:
        """Call this when user gives positive signal (e.g., clicks after a gesture)."""
        self._scores.record_positive(gesture_name)

    def play_learned_gesture(self, name: Optional[str] = None) -> None:
        """Play a random learned gesture (or a named one)."""
        if self._avatar is None:
            return
        lib = self._library.get_all()
        if not lib:
            return
        if name:
            g = self._library.get(name)
        else:
            # Weight towards higher-scored gestures
            weights = []
            for g in lib:
                sc = self._scores.get_score(g.name)
                weights.append(sc.score if sc else 0.5)
            total = sum(weights)
            if total == 0:
                g = random.choice(lib)
            else:
                rnd = random.uniform(0, total)
                cumulative = 0.0
                g = lib[0]
                for gi, w in zip(lib, weights):
                    cumulative += w
                    if rnd <= cumulative:
                        g = gi
                        break
        self._apply_learned_gesture(g)

    # ── Library access ────────────────────────────────────────────────────────

    def get_library_stats(self) -> dict:
        return {
            "total":    self._library.count(),
            "top":      [(s.name, round(s.score, 2), s.plays)
                         for s in self._scores.get_top(5)],
            "session":  round(time.time() - self._session_start, 1),
            "interactions": self._interactions,
        }

    # ── Background loop ───────────────────────────────────────────────────────

    def _learning_loop(self) -> None:
        """
        Periodically:
          1. Check if any gesture is ready to generate variants from
          2. Generate and trial a new variation
          3. After N plays, promote winners into the library permanently
        """
        cycle = 0
        while self._active:
            time.sleep(45)   # run every 45 seconds in background
            cycle += 1
            try:
                self._run_learning_cycle(cycle)
            except Exception:
                pass

    def _run_learning_cycle(self, cycle: int) -> None:
        top = self._scores.get_top(3)
        if not top:
            return

        # Pick a top scorer as base for new variation
        base_score = top[random.randint(0, min(2, len(top) - 1))]
        # Find its params (or create base params from name)
        base_params = self._library.get(base_score.name)
        if base_params is None:
            # Create base params from the scored built-in gesture name
            base_params = GestureParams(
                name=base_score.name,
                base_gesture=base_score.name,
            )

        # Every 3rd cycle, blend two gestures; otherwise mutate
        if cycle % 3 == 0 and len(top) >= 2:
            other_score = top[1]
            other_params = self._library.get(other_score.name) or GestureParams(
                name=other_score.name,
                base_gesture=other_score.name,
            )
            candidate = blend_gestures(base_params, other_params, t=random.uniform(0.3, 0.7))
        else:
            candidate = generate_variation(base_params, generation=cycle)

        # Add candidate to library for trialing
        self._library.add(candidate)

        # Schedule it to play once on the avatar
        if self._avatar:
            self._avatar.after(2000, lambda c=candidate: self._trial_candidate(c))

    def _trial_candidate(self, params: GestureParams) -> None:
        """Play a candidate gesture and observe the immediate result."""
        if self._avatar is None:
            return
        self._apply_learned_gesture(params)
        self._scores.record_play(params.name)

        # Auto-positive if user interacted recently (within 30s)
        if time.time() - self._last_interaction < 30:
            self._scores.record_positive(params.name)

    def _apply_learned_gesture(self, params: GestureParams) -> None:
        """
        Apply a GestureParams to the animator.
        Injects scale, speed, tint modifications before playing the base gesture.
        """
        if self._avatar is None or self._avatar._animator is None:
            return
        animator = self._avatar._animator

        # Temporarily override animator parameters
        try:
            orig_scale  = getattr(animator, "scale_override",  None)
            orig_speed  = getattr(animator, "speed_override",  None)
            orig_mirror = getattr(animator, "mirror_override", None)

            animator.scale_override  = (params.scale_x, params.scale_y)
            animator.speed_override  = params.speed
            animator.mirror_override = params.mirror

            animator.play_once(params.base_gesture)
        finally:
            self._avatar.after(
                int(2000 / params.speed),
                lambda: self._restore_animator_defaults(animator,
                                                        orig_scale, orig_speed, orig_mirror)
            )

    def _restore_animator_defaults(self, animator, scale, speed, mirror) -> None:
        animator.scale_override  = scale
        animator.speed_override  = speed
        animator.mirror_override = mirror

    def _seed_base_gestures(self) -> None:
        """Add canonical base gestures to the library as starting points."""
        base_names = ["float", "bounce", "wave", "tada", "think", "nod", "dance", "salute"]
        for name in base_names:
            p = GestureParams(
                name=name,
                base_gesture=name,
                origin="seed",
            )
            self._library.add(p)


# ── Singleton ─────────────────────────────────────────────────────────────────
_learner: Optional[MovementLearner] = None

def get_learner() -> MovementLearner:
    global _learner
    if _learner is None:
        _learner = MovementLearner()
    return _learner
