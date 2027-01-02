"""Every built-in pose template has a chest zoom. Planning only; nothing is rendered."""

from __future__ import annotations

import copy
import sys
from pathlib import Path

PIPE = Path(__file__).resolve().parent.parent
LIB = PIPE.parent.parent / "assets" / "pose_templates"
sys.path.insert(0, str(PIPE))

import pose_templates as pt  # noqa: E402
from clip_schema import validate_recipe  # noqa: E402


def remove_zoom_field(t):
    c = copy.deepcopy(t)
    c.pop("cleavage_zoom", None)
    return c


def test_every_loaded_template_has_chest_zoom_without_changing_timing():
    ts = pt.all_templates(LIB, None)
    chains = pt.heavy_recipes(LIB)
    by_id = {t["id"]: t for t in ts}
    sources = {t["source"]["clip"] for t in ts}
    assert len(ts) >= 493

    for t in ts:
        assert pt.validate_template(t, builtin=True) == [], t["id"]
        assert t["tags"].count("cleavage_zoom") == 1, t["id"]
        base = remove_zoom_field(t)
        if t["id"] in chains:
            base_by_id = dict(by_id)
            base_by_id[t["id"]] = base
            recipe = pt.chain_recipe(t["id"], chains[t["id"]], by_id, name="check")
            original = pt.chain_recipe(t["id"], chains[t["id"]], base_by_id, name="check")
            assert t["id"] in by_id
        else:
            recipe = pt.template_recipe(t, name="check")
            original = pt.template_recipe(base, name="check")

        if "cleavage_zoom" in t:
            z = recipe["post"]["zoom"]
            assert z == t["cleavage_zoom"], t["id"]
            assert 1.01 < z["zmax"] <= 1.4
        else:
            # This template already had a chest zoom; keep its existing framing.
            assert recipe["post"]["zoom"] is None, t["id"]

        rest = copy.deepcopy(recipe)
        rest["post"]["zoom"] = original["post"]["zoom"]
        assert rest == original, t["id"]
        if t["source"]["kind"] == "clip":
            v = validate_recipe(recipe, sources)
            assert v["post"]["zoom"] == recipe["post"]["zoom"], t["id"]


def test_planner_and_combine_apply_chest_zoom_and_keep_explicit_zoom():
    ts = pt.all_templates(LIB, None)
    by_id = {t["id"]: t for t in ts}
    for tid in ("pt_sit_down", "pt_heavy_sit_down_there_and_back",
                "pt_set_sit_lean_stretch_stand", "pt_goofy_window_perch", "pt_set_goofy_seated_silly"):
        t = by_id[tid]
        r = pt.plan_from_templates(ts, "", [tid], batch=1, seed=1)["recipes"][0]["recipe"]
        assert r["post"]["zoom"] == t["cleavage_zoom"]
        assert all(s["speed"] == 1.0 for s in r["segments"])

    t = by_id["pt_sit_down"]
    m = by_id["pt_hip_sway"]
    assert pt.combine_recipe(t, m)["post"]["zoom"] == t["cleavage_zoom"]
    explicit = {"zmax": 1.4, "focus_x": 0.5, "focus_y": 0.45}
    assert pt.template_recipe(t, zoom=1.4)["post"]["zoom"] == explicit
    assert pt.combine_recipe(t, m, zoom=1.4)["post"]["zoom"] == explicit

    bad = copy.deepcopy(t)
    bad["cleavage_zoom"]["zmax"] = 3
    assert any("bad cleavage_zoom" in e for e in pt.validate_template(bad))


def test_previously_existing_chest_zooms_are_preserved():
    ts = pt.all_templates(LIB, None)
    by_id = {t["id"]: t for t in ts}
    for tid in ("pt_thirsty_pant_drool_lean",):
        t = by_id[tid]
        assert "cleavage_zoom" in t["tags"]
        assert "cleavage_zoom" not in t
        assert pt.template_recipe(t)["post"]["zoom"] is None

    face = by_id["pt_halloween__seduce_lip_bite_glance"]
    assert "face_zoom" in face["tags"] and "cleavage_zoom" in face["tags"]
