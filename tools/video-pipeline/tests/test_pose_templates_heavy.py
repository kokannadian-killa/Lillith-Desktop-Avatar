"""Tests for the add-only heavy templates and clip sets
(assets/pose_templates/heavy_templates.json + heavy_recipes.json).

Planning only: nothing here renders video or images."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

PIPE = Path(__file__).resolve().parent.parent
REPO = PIPE.parent.parent
LIB = REPO / "assets" / "pose_templates"
sys.path.insert(0, str(PIPE))

import pose_templates as pt  # noqa: E402
from clip_schema import validate_recipe  # noqa: E402

BASE_COUNT = 329
MIN_NEW = 100


def base_ids() -> set[str]:
    return {t["id"] for t in json.loads((LIB / "library.json").read_text(encoding="utf-8"))["templates"]}


def run(*args: str, user: Path) -> subprocess.CompletedProcess:
    env = dict(os.environ, LILLITH_POSE_TEMPLATES=str(user))
    return subprocess.run([sys.executable, str(PIPE / "pose_templates.py"), *args],
                          capture_output=True, text=True, env=env, timeout=300)


def test_heavy_files_validate_and_keep_every_existing_template():
    base = json.loads((LIB / "library.json").read_text(encoding="utf-8"))["templates"]
    assert len(base) >= BASE_COUNT
    assert pt.heavy_problems(LIB) == []
    lib = pt.load_builtin(LIB)
    ids = [t["id"] for t in lib["templates"]]
    assert len(ids) == len(set(ids))
    assert [t["id"] for t in base] == ids[: len(base)], "existing templates stay first and unchanged"
    assert ids[: len(base)] and all(a == b for a, b in zip(base, lib["templates"]))


def test_counts_of_new_heavy_templates_and_clip_sets():
    recipes = pt.heavy_recipes(LIB)
    heavy = [k for k, r in recipes.items() if r["kind"] == "heavy"]
    sets = [k for k, r in recipes.items() if r["kind"] == "clip_set"]
    assert len(heavy) + len(sets) >= MIN_NEW
    assert len(heavy) >= 100
    assert len(sets) >= 10
    assert "pt_set_sit_lean_stretch_stand" in sets
    assert "pt_set_window_perch_slip_recover_wave" in sets
    loaded = {t["id"] for t in pt.all_templates(LIB, None)}
    assert set(recipes) <= loaded


def test_new_templates_borrow_existing_thumbnails_and_are_adult_clothed():
    recipes = pt.heavy_recipes(LIB)
    base = {t["id"]: t for t in json.loads((LIB / "library.json").read_text(encoding="utf-8"))["templates"]}
    for t in pt.load_builtin(LIB)["templates"]:
        if t["id"] not in recipes:
            continue
        assert pt.validate_template(t, builtin=True) == []
        b = base[t["based_on"]]
        assert t["thumbnail"] == b["thumbnail"] and (LIB / t["thumbnail"]).is_file()
        for k in t["key_poses"]:
            assert (LIB / k["thumbnail"]).is_file()
        assert t["outfit"] == b["outfit"]
        text = (t["name"] + " " + " ".join(t["tags"])).lower()
        for bad in ("nude", "naked", "topless", "undress", "sex"):
            assert bad not in text, (t["id"], bad)
    drool = [t for t in pt.load_builtin(LIB)["templates"] if "drool_cleavage" in t["tags"]]
    assert len(drool) >= 3


def test_every_chain_recipe_is_valid_for_the_remix_schema():
    recipes = pt.heavy_recipes(LIB)
    ts = pt.all_templates(LIB, None)
    by_id = {t["id"]: t for t in ts}
    sources = {t["source"]["clip"] for t in ts}
    for tid, r in recipes.items():
        chain = pt.chain_recipe(tid, r, by_id)
        v = validate_recipe(chain, sources)
        assert 2 <= len(v["segments"]) <= 6
        assert all(s["speed"] == 1.0 for s in v["segments"])
        assert v["max_frames"] == 240
        frames = 0.0
        for s, seg in zip(r["steps"], v["segments"]):
            frames += (seg["end_frac"] - seg["start_frac"]) * by_id[s["template"]]["motion"]["frames"]
        assert frames <= 241, (tid, frames)


def test_plan_and_sets_listing_use_the_chains(tmp_path):
    r = run("plan", "--templates", "pt_set_sit_lean_stretch_stand", "--batch", "1", user=tmp_path)
    assert r.returncode == 0, r.stdout + r.stderr
    plan = json.loads(r.stdout)
    rec = plan["recipes"][0]["recipe"]
    assert [s["source"] for s in rec["segments"]] == ["sit_down", "lean_forward", "sit_stretch_yawn", "stand_up"]
    r = run("plan", "--templates", "pt_heavy_sit_down_there_and_back", "--batch", "1", user=tmp_path)
    assert r.returncode == 0, r.stdout + r.stderr
    segs = json.loads(r.stdout)["recipes"][0]["recipe"]["segments"]
    assert len(segs) == 2 and segs[1]["reverse"] is True
    r = run("sets", "--kind", "clip_set", user=tmp_path)
    assert r.returncode == 0, r.stdout + r.stderr
    assert json.loads(r.stdout)["count"] >= 10
    # existing single templates plan exactly as before: one segment
    r = run("plan", "--templates", "pt_blow_kiss", "--batch", "1", user=tmp_path)
    assert len(json.loads(r.stdout)["recipes"][0]["recipe"]["segments"]) == 1


def test_clip_planner_dry_run_plans_a_clip_set(tmp_path):
    env = dict(os.environ, LILLITH_POSE_TEMPLATES=str(tmp_path / "u"))
    r = subprocess.run([sys.executable, str(PIPE / "clip_planner.py"), "--no-llm", "--plan-only",
                        "--out", str(tmp_path / "a"), "--templates", "pt_set_window_perch_slip_recover_wave",
                        "--batch", "1"], capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr
    out = json.loads(r.stdout)
    assert out["planner"] == "pose_templates"
    assert len(out["recipes"][0]["recipe"]["segments"]) == 4
    assert not (tmp_path / "a").exists() or not any((tmp_path / "a").rglob("*.mp4"))


def test_make_refuses_speed_change_on_multi_step_templates(tmp_path):
    r = run("make", "--template", "pt_set_sit_lean_stretch_stand", "--speed", "0.5",
            "--out", str(tmp_path / "o"), user=tmp_path / "u")
    assert r.returncode == 2 and "multi-step" in (r.stdout + r.stderr)
    assert not (tmp_path / "o").exists() or not any((tmp_path / "o").rglob("*.mp4"))
