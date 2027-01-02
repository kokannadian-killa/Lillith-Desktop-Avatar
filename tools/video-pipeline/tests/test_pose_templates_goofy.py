"""Validation for the add-only playful goofy-face templates. Planning only; no rendering."""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

PIPE = Path(__file__).resolve().parent.parent
REPO = PIPE.parent.parent
LIB = REPO / "assets" / "pose_templates"
sys.path.insert(0, str(PIPE))

import pose_templates as pt  # noqa: E402
from clip_schema import validate_recipe  # noqa: E402


def data():
    return json.loads((LIB / pt.GOOFY_FILE).read_text(encoding="utf-8"))


def test_goofy_entries_validate_and_keep_existing_templates():
    d = data()
    assert d["schema"] == "lillith-pose-templates-heavy"
    assert pt.expansion_problems(LIB) == []
    recipes = d["recipes"]
    new_ids = [t["id"] for t in d["templates"]]
    assert len(new_ids) == len(set(new_ids))
    assert set(new_ids) == set(recipes)
    assert sum(r["kind"] == "heavy" for r in recipes.values()) >= 20
    assert sum(r["kind"] == "clip_set" for r in recipes.values()) >= 3

    base = json.loads((LIB / "library.json").read_text(encoding="utf-8"))["templates"]
    heavy = json.loads((LIB / pt.HEAVY_FILE).read_text(encoding="utf-8"))["templates"]
    previous = base + heavy
    loaded = pt.load_builtin(LIB)["templates"]
    assert loaded[:len(previous)] == previous
    assert [t["id"] for t in loaded[len(previous):]] == new_ids
    assert not set(new_ids) & {t["id"] for t in previous}
    assert set(new_ids) <= set(pt.heavy_recipes(LIB))


def test_goofy_prompts_and_tags_describe_adult_clothed_playful_face():
    d = data()
    base = {t["id"]: t for t in json.loads((LIB / "library.json").read_text(encoding="utf-8"))["templates"]}
    for t in d["templates"]:
        assert pt.validate_template(t, builtin=True) == []
        b = base[t["based_on"]]
        assert t["outfit"] == "canonical"
        assert t["thumbnail"] == b["thumbnail"]
        assert (LIB / t["thumbnail"]).is_file()
        for k in t["key_poses"]:
            assert (LIB / k["thumbnail"]).is_file(), (t["id"], k)
        assert {"playful", "crossed_eyes", "tongue_out", "drool"} <= set(t["tags"])
        prompt = t["prompt"].lower()
        for phrase in ("adult", "grown-up face", "playful goofy expression", "eyes crossed",
                       "tongue poking out", "drool strand", "outfit stays on"):
            assert phrase in prompt, (t["id"], phrase)
        if "drool_cleavage" in t["tags"]:
            assert "into her cleavage" in prompt
        text = (t["name"] + " " + " ".join(t["tags"])).lower()
        assert not re.search(r"\b(nude|naked|topless|undress|sex|child|teen|loli)\b", text), t["id"]
        parts = [base[s["template"]] for s in d["recipes"][t["id"]]["steps"]]
        assert all(t["severity"] >= (p["severity"] or 0) for p in parts)
        assert "Not newly drawn art" in t["origin_note"]


def test_goofy_recipes_are_valid_normal_speed_chains():
    d = data()
    ts = pt.all_templates(LIB, None)
    by_id = {t["id"]: t for t in ts}
    sources = {t["source"]["clip"] for t in ts}
    for tid, r in d["recipes"].items():
        planned = pt.plan_from_templates(ts, "", [tid], batch=1, seed=1)["recipes"][0]["recipe"]
        v = validate_recipe(planned, sources)
        expected = [by_id[s["template"]]["source"]["clip"] for s in r["steps"]]
        assert [s["source"] for s in v["segments"]] == expected
        assert 2 <= len(v["segments"]) <= 6
        assert all(s["speed"] == 1.0 for s in v["segments"])
        frames = sum((s["end_frac"] - s["start_frac"]) * by_id[step["template"]]["motion"]["frames"]
                     for step, s in zip(r["steps"], v["segments"]))
        assert frames <= 241, (tid, frames)
    motions = {s["template"] for r in d["recipes"].values() for s in r["steps"]}
    assert {"pt_lean_forward", "pt_sit_down", "pt_blink_wink", "pt_hip_sway", "pt_perch_sit"} <= motions


def copy_library(tmp_path: Path) -> Path:
    lib = tmp_path / "lib"
    lib.mkdir()
    for name in ("library.json", pt.HEAVY_FILE, pt.HEAVY_RECIPES_FILE, pt.GOOFY_FILE):
        shutil.copyfile(LIB / name, lib / name)
    shutil.copytree(LIB / "thumbs", lib / "thumbs")
    return lib


def test_goofy_duplicates_never_replace_existing_templates(tmp_path):
    lib = copy_library(tmp_path)
    d = data()
    heavy = json.loads((lib / pt.HEAVY_FILE).read_text(encoding="utf-8"))["templates"][0]
    duplicate = dict(d["templates"][0], id=heavy["id"], name="Duplicate")
    old_id = d["templates"][0]["id"]
    d["recipes"][heavy["id"]] = d["recipes"].pop(old_id)
    d["templates"][0] = duplicate
    (lib / pt.GOOFY_FILE).write_text(json.dumps(d), encoding="utf-8")

    loaded = pt.load_builtin(lib)
    matches = [t for t in loaded["templates"] if t["id"] == heavy["id"]]
    assert matches == [heavy]
    original_recipes = json.loads((lib / pt.HEAVY_RECIPES_FILE).read_text(encoding="utf-8"))["recipes"]
    assert loaded["_heavy_recipes"][heavy["id"]] == original_recipes[heavy["id"]]
    assert any("duplicate id across expansions" in p for p in pt.expansion_problems(lib))


def test_goofy_file_is_optional_and_cli_lists_entries(tmp_path):
    lib = copy_library(tmp_path)
    env = dict(os.environ, LILLITH_POSE_TEMPLATES=str(tmp_path / "user"))
    r = subprocess.run([sys.executable, str(PIPE / "pose_templates.py"), "sets", "--lib", str(lib),
                        "--kind", "clip_set"], capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr
    ids = {row["id"] for row in json.loads(r.stdout)["sets"]}
    assert "pt_set_goofy_sit_lean_wink" in ids
    assert "pt_set_sit_lean_stretch_stand" in ids

    (lib / pt.GOOFY_FILE).unlink()
    loaded = pt.load_builtin(lib)
    assert not any(t["id"] in data()["recipes"] for t in loaded["templates"])
    assert pt.expansion_problems(lib) == []
