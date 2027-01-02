#!/usr/bin/env python3
"""Lillith's self-serve clip creator: she makes her own new clips from what she has.

Picks source clips from her own library (the generated asset clips and her
saved clips), asks the local loopback planner for recipes (or uses the
deterministic CPU planner), and writes a *proposal* into
<staging>/self-serve/. Nothing is rendered and nothing is added to her
poses here: the desktop Pose Builder shows the proposal on the existing
Soul Contract card, and only Ko's mouse-click Yes renders it. Each rendered
clip still needs its own Approve click before it is saved.

Only her own material is used: clips marked as made from an uploaded
video/photo (from_upload) are never picked.

Hard limits (same code as the rest of the clip creator, clip_schema.py):
minors / young-seeming characters are refused; sexual or deepfake content of
real people from uploaded footage is refused. Her own adult clips have no
other content restriction.

Local only: the planner talks to 127.0.0.1 only; nothing is downloaded.
"""

from __future__ import annotations

import argparse
import json
import os
import random
import sys
import time
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import clip_planner  # noqa: E402
from clip_remix import discover_clips  # noqa: E402
from clip_schema import (  # noqa: E402
    SchemaError,
    check_safety,
    check_texts,
    clip_from_upload,
    sanitize_slug,
    validate_loopback_url,
    validate_recipe,
)

PROPOSAL_SUBDIR = "self-serve"
PROPOSAL_PREFIX = "proposal-"

# Requests she picks from when nobody typed one. All about her own adult self.
OWN_IDEAS = [
    "slow sultry ping-pong loop with a teasing zoom and neon rim",
    "explicit nude teasing loop, slow and seductive, with a close zoom",
    "playful bouncy remix splicing two of my clips with heart glow",
    "reverse then forward seamless loop, warm tint, lingering close-up",
    "seductive strip-tease style remix, slow speed, vignette",
    "confident strut remixed into a smooth idle loop with cool tint",
]


def default_data_dir() -> Path | None:
    """Same rule as the desktop app: XDG_DATA_HOME, else ~/.local/share, + /lillith."""
    xdg = os.environ.get("XDG_DATA_HOME", "").strip()
    if xdg:
        return Path(xdg) / "lillith"
    if os.name == "nt":
        la = os.environ.get("LOCALAPPDATA", "").strip()
        if la:
            return Path(la) / "lillith"
    home = os.environ.get("HOME", "").strip()
    return Path(home) / ".local" / "share" / "lillith" if home else None


def default_user_clips_dir() -> Path | None:
    env = os.environ.get("LILLITH_USER_CLIPS", "").strip()
    if env == "0":
        return None
    if env:
        return Path(env)
    d = default_data_dir()
    return d / "user-clips" if d else None


def own_clips(dirs: list[Path]) -> tuple[dict[str, dict[str, Any]], list[str]]:
    """Her own loadable clips, and the names skipped because they came from an upload."""
    catalog = discover_clips(*dirs)
    own: dict[str, dict[str, Any]] = {}
    skipped: list[str] = []
    for name, ent in catalog.items():
        if clip_from_upload(ent.get("dir") or "", name):
            skipped.append(name)
        else:
            own[name] = ent
    return own, skipped


def pick_sources(names: list[str], seed: int, count: int = 3) -> list[str]:
    """She picks a few of her own clips (deterministic for a given seed)."""
    pool = sorted(names)
    rng = random.Random(seed)
    rng.shuffle(pool)
    return sorted(pool[: max(1, min(count, len(pool)))])


def plan_own(
    request: str,
    sources: list[str],
    catalog: dict[str, dict[str, Any]],
    batch: int,
    seed: int,
    *,
    use_llm: bool,
    llm_url: str,
    llm_model: str,
    llm_timeout: float,
) -> tuple[list[dict[str, Any]], str, str, list[str]]:
    """Plan recipes with the local planner, falling back to the CPU planner."""
    notes: list[str] = []
    recipes: list[dict[str, Any]] = []
    planner_kind = "deterministic"
    model_used = ""
    allowed = set(sources)
    if use_llm:
        summary = [
            {
                "name": n,
                "frames": catalog[n]["frame_count"],
                "fps": catalog[n]["fps"],
                "loop": catalog[n]["loop"],
                "style": catalog[n]["style"],
            }
            for n in sources
        ]
        try:
            raw_list, model_used = clip_planner.call_local_llm(
                llm_url, llm_model, request, summary, batch, seed, timeout=llm_timeout
            )
            for idx, raw in enumerate(raw_list[:batch]):
                try:
                    recipes.append(validate_recipe(raw, allowed, default_seed=seed + idx))
                except SchemaError as exc:
                    notes.append(f"local model recipe #{idx + 1} rejected by schema ({exc})")
            if recipes:
                planner_kind = "llm"
        except Exception as exc:  # noqa: BLE001
            notes.append(f"local model unavailable ({exc}); deterministic CPU planner used")
    if len(recipes) < batch:
        need = batch - len(recipes)
        recipes.extend(clip_planner.deterministic_plan(request, sources, need, seed + 1000 + len(recipes)))
        if planner_kind == "llm":
            planner_kind = "llm+deterministic"
    return recipes, planner_kind, model_used, notes


def prepare(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    request = (args.request or "").strip()
    if not request:
        request = OWN_IDEAS[random.Random(args.seed).randrange(len(OWN_IDEAS))]
    ok, reason = check_safety(request, has_uploaded_footage=False)
    if not ok:
        return 2, {"event": "error", "msg": reason}

    dirs: list[Path] = [Path(d) for d in args.clips_dir] or [REPO / "assets" / "generated"]
    user_dir = Path(args.user_clips_dir) if args.user_clips_dir else default_user_clips_dir()
    if user_dir:
        dirs.append(user_dir)
    own, skipped = own_clips(dirs)
    if not own:
        return 1, {"event": "error", "msg": "None of her own clips were found to make something new from."}

    wanted = [s.strip() for s in (args.sources or "").split(",") if s.strip()]
    if wanted:
        bad_upload = [w for w in wanted if w in skipped]
        if bad_upload:
            return 2, {
                "event": "error",
                "msg": "Refused by real-person safety policy: clips made from uploaded footage "
                f"({', '.join(bad_upload)}) are not used for her own self-made clips.",
            }
        sources = [w for w in wanted if w in own]
        if not sources:
            return 1, {"event": "error", "msg": f"None of the requested sources are her own clips: {wanted}"}
    else:
        sources = pick_sources(list(own.keys()), args.seed, args.pick)

    batch = max(1, min(6, int(args.batch)))
    llm_timeout = clip_planner.resolve_llm_timeout(args.llm_timeout)
    if not args.no_llm:
        validate_loopback_url(args.llm_url)
    recipes, planner_kind, model_used, notes = plan_own(
        request, sources, own, batch, args.seed,
        use_llm=not args.no_llm, llm_url=args.llm_url, llm_model=args.llm_model, llm_timeout=llm_timeout,
    )
    ok, reason = check_texts(clip_planner.recipe_texts(recipes), has_uploaded_footage=False)
    if not ok:
        return 2, {"event": "error", "msg": reason}

    out_root = Path(args.out) if args.out else None
    if out_root is None:
        d = default_data_dir()
        if d is None:
            return 1, {"event": "error", "msg": "No data folder (set HOME / LOCALAPPDATA or --out)."}
        out_root = d / "import-staging"
    pdir = out_root / PROPOSAL_SUBDIR
    pdir.mkdir(parents=True, exist_ok=True)
    stamp = int(time.time() * 1000)
    pid = f"{stamp}-{os.getpid()}"
    proposal = {
        "kind": "lillith-self-serve-clip",
        "version": 1,
        "id": pid,
        "by": "lillith",
        "status": "prepared",
        "request": request,
        "sources": sources,
        "skipped_from_upload": sorted(skipped),
        "batch": len(recipes),
        "seed": args.seed,
        "planner": planner_kind,
        "model": model_used,
        "recipes": recipes,
        "clips_dirs": [str(d) for d in dirs],
        "needs_approval": "Soul Contract mouse-click Yes in Settings > Pose Builder before rendering; "
                          "each rendered clip needs its own Approve click before it is saved.",
        "notes": notes,
        "created_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }
    name = f"{PROPOSAL_PREFIX}{sanitize_slug(pid, 'proposal')}.json"
    tmp = pdir / f".{name}.tmp"
    tmp.write_text(json.dumps(proposal, indent=2) + "\n", encoding="utf-8")
    os.replace(tmp, pdir / name)
    return 0, {"event": "prepared", "proposal": str(pdir / name), **proposal}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Lillith prepares her own new clip from her existing clips (proposal only).")
    ap.add_argument("--out", default=None, help="Staging root (default <data>/lillith/import-staging); proposal goes in <out>/self-serve/")
    ap.add_argument("--clips-dir", action="append", default=[], help="Her generated clip library (default assets/generated)")
    ap.add_argument("--user-clips-dir", default=None, help="Her saved clips (default <data>/lillith/user-clips)")
    ap.add_argument("--sources", default="", help="Optional comma-separated own clips to use (default: she picks)")
    ap.add_argument("--pick", type=int, default=3, help="How many of her clips she picks when --sources is empty")
    ap.add_argument("--request", default="", help="Optional request (default: she picks an idea)")
    ap.add_argument("--batch", type=int, default=2)
    ap.add_argument("--seed", type=int, default=None)
    ap.add_argument("--llm-url", default=clip_planner.DEFAULT_LLM_URL)
    ap.add_argument("--llm-model", default="")
    ap.add_argument("--llm-timeout", type=float, default=None)
    ap.add_argument("--no-llm", action="store_true", help="Use the deterministic CPU planner only")
    args = ap.parse_args(argv)
    if args.seed is None:
        args.seed = int(time.time()) & 0x7FFFFFFF
    try:
        rc, ev = prepare(args)
    except ValueError as exc:
        rc, ev = 1, {"event": "error", "msg": str(exc)}
    print(json.dumps(ev, separators=(",", ":")))
    return rc


if __name__ == "__main__":
    sys.exit(main())
