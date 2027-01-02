"""Tests for Lillith's pose template library (tools/video-pipeline/pose_templates.py)
and the clip creator's --templates hook. Everything runs locally."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

import pytest
from PIL import Image

PIPE = Path(__file__).resolve().parent.parent
REPO = PIPE.parent.parent
LIB = REPO / "assets" / "pose_templates"
sys.path.insert(0, str(PIPE))

import pose_templates as pt  # noqa: E402


def _art_pulled() -> bool:
    p = REPO / "assets" / "generated" / "blow_kiss" / "blow_kiss.mp4"
    return p.is_file() and not pt.is_lfs_pointer(p)


# CI checks out without Git LFS art; these tests read or remix the real clips.
needs_art = pytest.mark.skipif(not _art_pulled(), reason="clip art not pulled (Git LFS)")


def run(*args: str, user: Path | None = None) -> subprocess.CompletedProcess:
    env = dict(os.environ)
    if user is not None:
        env["LILLITH_POSE_TEMPLATES"] = str(user)
    return subprocess.run([sys.executable, str(PIPE / "pose_templates.py"), *args],
                          capture_output=True, text=True, env=env, timeout=300)


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def test_library_schema_and_thumbnails():
    lib = json.loads((LIB / "library.json").read_text(encoding="utf-8"))
    ts = lib["templates"]
    assert len(ts) >= 329
    ids = [t["id"] for t in ts]
    assert len(ids) == len(set(ids)), "duplicate template ids"
    for t in ts:
        for k in ("id", "name", "category", "tags", "source", "key_poses", "motion", "thumbnail"):
            assert k in t, f"{t.get('id')} lacks {k}"
        assert t["category"] in pt.CATEGORIES
        assert (LIB / t["thumbnail"]).is_file(), f"missing thumbnail {t['thumbnail']}"


@needs_art
def test_shipped_sources_resolve_and_match_hash():
    lib = json.loads((LIB / "library.json").read_text(encoding="utf-8"))
    checked = 0
    for t in lib["templates"]:
        s = t["source"]
        if s["availability"] != "shipped":
            continue
        p = REPO / s["path"]
        if not p.is_file() or pt.is_lfs_pointer(p):
            continue  # art not pulled in this checkout
        assert sha(p) == s["sha256"], f"{t['id']}: source changed"
        checked += 1
    assert checked > 0


@needs_art
def test_verify_reports_no_problems():
    r = run("verify")
    assert r.returncode == 0, r.stdout + r.stderr
    out = json.loads(r.stdout)
    assert out.get("problems", 0) in (0, [], None), out


def test_list_search_categories_show(tmp_path):
    r = run("search", "--query", "kiss", user=tmp_path)
    assert r.returncode == 0
    assert any(t["id"] == "pt_blow_kiss" for t in json.loads(r.stdout)["templates"])
    r = run("categories", user=tmp_path)
    assert r.returncode == 0 and "allure" in json.loads(r.stdout)["categories"]
    r = run("show", "pt_blow_kiss", user=tmp_path)
    assert r.returncode == 0 and json.loads(r.stdout)["id"] == "pt_blow_kiss"
    r = run("show", "pt_nope", user=tmp_path)
    assert r.returncode == 2


def test_plan_from_template_ids(tmp_path):
    r = run("plan", "--templates", "pt_blow_kiss", "--batch", "2", user=tmp_path)
    assert r.returncode == 0, r.stdout
    plan = json.loads(r.stdout)
    assert len(plan["recipes"]) == 2 and "pt_blow_kiss" in plan["picked"]


WRITES = [
    ("save-as-template", "--clip", "blow_kiss"),
    ("duplicate", "pt_blow_kiss"),
    ("rename", "user_x", "y"),
    ("tag", "user_x", "--add", "a"),
    ("export", "--out", "OUT"),
]


@pytest.mark.parametrize("args", WRITES)
def test_writes_need_approval(tmp_path, args):
    args = [a if a != "OUT" else str(tmp_path / "e.zip") for a in args]
    user = tmp_path / "user"
    r = run(*args, user=user)
    assert r.returncode == 2
    assert "Soul Contract" in r.stdout
    assert not user.exists() or not any(user.glob("*.json"))
    assert not (tmp_path / "e.zip").exists()


@needs_art
def test_save_duplicate_rename_tag_are_add_only(tmp_path):
    user = tmp_path / "user"
    before = sha(LIB / "library.json")
    r = run("save-as-template", "--clip", "blow_kiss", "--name", "My kiss", "--approved", user=user)
    assert r.returncode == 0, r.stdout + r.stderr
    assert json.loads(r.stdout)["saved"] == "user_my_kiss"
    saved = json.loads((user / "user_my_kiss.json").read_text())
    assert saved["source"]["path"].startswith("assets/generated/blow_kiss/")
    first = sha(user / "user_my_kiss.json")
    r = run("save-as-template", "--clip", "blow_kiss", "--name", "My kiss", "--approved", user=user)
    assert r.returncode == 0, r.stdout + r.stderr
    assert sha(user / "user_my_kiss.json") == first, "existing template was replaced"
    assert (user / "user_my_kiss_2.json").is_file()
    r = run("duplicate", "pt_blow_kiss", "--approved", user=user)
    assert r.returncode == 0, r.stdout
    dup = json.loads(r.stdout)["as"]
    r = run("rename", dup, "Kiss copy", "--approved", user=user)
    assert r.returncode == 0 and json.loads((user / f"{dup}.json").read_text())["name"] == "Kiss copy"
    r = run("tag", dup, "--add", "favourite", "--approved", user=user)
    assert r.returncode == 0 and "favourite" in json.loads(r.stdout)["tags"]
    r = run("rename", "pt_blow_kiss", "nope", "--approved", user=user)
    assert r.returncode == 2, "built-ins must never be modified"
    assert sha(LIB / "library.json") == before
    r = run("list", user=user)
    assert json.loads(r.stdout)["count"] >= 329 + 3


def test_save_from_still_upload(tmp_path):
    user = tmp_path / "user"
    img = tmp_path / "pose.png"
    Image.new("RGBA", (200, 300), (200, 80, 150, 255)).save(img)
    r = run("save-as-template", "--input", str(img), "--approved", user=user)
    assert r.returncode == 2, "uploads need the attestation"
    r = run("save-as-template", "--input", str(img), "--attest", "my own art of Lillith, an adult",
            "--attest-adult", "yes", "--approved", user=user)
    assert r.returncode == 0, r.stdout + r.stderr
    tid = json.loads(r.stdout)["saved"]
    t = json.loads((user / f"{tid}.json").read_text())
    assert t["source"]["path"].startswith("user:")
    assert img.is_file(), "the upload itself is never moved or removed"


def test_export_import_roundtrip_is_add_only(tmp_path):
    user = tmp_path / "user"
    z = tmp_path / "t.zip"
    r = run("export", "--ids", "pt_blow_kiss", "--out", str(z), "--approved", user=user)
    assert r.returncode == 0, r.stdout + r.stderr
    with zipfile.ZipFile(z) as zf:
        assert "templates.json" in zf.namelist()
    r = run("import", str(z), user=user)
    assert r.returncode == 2
    r = run("import", str(z), "--approved", user=user)
    assert r.returncode == 0, r.stdout + r.stderr
    n1 = len(list(user.glob("user_*.json")))
    r = run("import", str(z), "--approved", user=user)
    assert r.returncode == 0
    assert len(list(user.glob("user_*.json"))) == n1 + 1, "re-import must add, not replace"


def test_path_safety(tmp_path):
    user = tmp_path / "user"
    for bad in ("../../etc/passwd", "..", "a/b"):
        r = run("rename", bad, "x", "--approved", user=user)
        assert r.returncode == 2
    assert not (tmp_path.parent / "passwd.json").exists()
    with pytest.raises(pt.TemplateError):
        pt.safe_join(user, "../escape.json")


@needs_art
def test_derive_and_gen_request_are_local(tmp_path):
    r = run("derive", "pt_blow_kiss", "--out", str(tmp_path / "ref"), user=tmp_path / "u")
    assert r.returncode == 0, r.stdout + r.stderr
    assert json.loads(r.stdout)["written"]
    r = run("gen-request", "pt_blow_kiss", user=tmp_path / "u")
    assert r.returncode == 0, r.stdout + r.stderr
    assert "adult" in r.stdout.lower()


@needs_art
def test_contact_sheet(tmp_path):
    out = tmp_path / "sheet.png"
    r = run("contact-sheet", "--out", str(out), "--category", "sit", user=tmp_path / "u")
    assert r.returncode == 0, r.stdout + r.stderr
    assert out.is_file()


def test_make_refuses_reference_only(tmp_path):
    r = run("make", "--template", "pt_knife_flick", "--out", str(tmp_path / "o"), user=tmp_path / "u")
    assert r.returncode == 2 and "reference-only" in r.stdout


@needs_art
def test_clip_planner_accepts_template_ids(tmp_path):
    env = dict(os.environ, LILLITH_POSE_TEMPLATES=str(tmp_path / "u"))
    base = [sys.executable, str(PIPE / "clip_planner.py"), "--no-llm", "--plan-only"]
    r = subprocess.run(base + ["--out", str(tmp_path / "a"), "--templates", "pt_blow_kiss", "--batch", "1"],
                       capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr
    assert json.loads(r.stdout)["planner"] == "pose_templates"
    r = subprocess.run(base + ["--out", str(tmp_path / "b"), "--templates", "pt_nope"],
                       capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 2
    # existing behaviour without --templates is unchanged
    r = subprocess.run(base + ["--out", str(tmp_path / "c"), "--sources", "blow_kiss", "--batch", "1"],
                       capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr
    assert json.loads(r.stdout)["planner"] == "deterministic"

@needs_art
def test_save_staged_clip_as_template_then_listed(tmp_path):
    # a staged clip lives in <staging>/<job>/<clip>/, like the Templates screen writes it
    job = tmp_path / "staging" / "job-1-1"
    job.mkdir(parents=True)
    shutil.copytree(REPO / "assets" / "generated" / "blow_kiss", job / "blow_kiss")
    user = tmp_path / "u"
    env = dict(os.environ, LILLITH_POSE_TEMPLATES=str(user))
    r = subprocess.run([sys.executable, str(PIPE / "pose_templates.py"),
                        "save-as-template", "--clip", "blow_kiss", "--creation", "--name", "staged kiss",
                        "--user-clips-dir", str(job), "--approved"],
                       capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr
    tid = json.loads(r.stdout)["saved"]
    assert tid == "user_staged_kiss"
    saved = json.loads((user / f"{tid}.json").read_text())
    assert saved["source"]["kind"] == "creation"
    r = subprocess.run([sys.executable, str(PIPE / "pose_templates.py"), "list"],
                       capture_output=True, text=True, env=env, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr
    assert tid in r.stdout


def test_feedback_orders_plan_but_never_drops(tmp_path, monkeypatch):
    user = tmp_path / "pose-templates"
    user.mkdir()
    monkeypatch.setenv("LILLITH_POSE_TEMPLATES", str(user))
    ts = pt.all_templates(LIB, user)
    base = pt.plan_from_templates(ts, "slow", [], 3, 7)["picked"]
    fb = tmp_path / pt.FEEDBACK_FILE
    # Corrupt feedback is ignored.
    fb.write_text("{broken", encoding="utf-8")
    assert pt.load_feedback() == {}
    assert pt.plan_from_templates(ts, "slow", [], 3, 7)["picked"] == base
    liked, rejected = base[-1], base[0]
    fb.write_text(json.dumps({"version": 1, "choices": {liked: "liked", rejected: "rejected"}}),
                  encoding="utf-8")
    picked = pt.plan_from_templates(ts, "slow", [], 3, 7)["picked"]
    assert picked[0] == liked
    assert rejected not in picked or picked.index(rejected) > picked.index(liked)
    # An explicitly chosen template is still used even if rejected.
    plan = pt.plan_from_templates(ts, "slow", [rejected], 1, 7)
    assert rejected in plan["picked"]
