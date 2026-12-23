import os, sys, json, subprocess, shutil
from multiprocessing import Pool
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fringeqa as F
L = "/workspace/lillith"; OUT = F.OUT
G = ["git", "-C", f"{L}/wt-nowhite"]
NR_REF = "fix/no-white-fringe-nr"
owners = [("polish", f"{L}/wt-nowhite", "abcdef"), ("newbot-gm", f"{L}/wt-nowhite-gm", "ghijklm"),
          ("wizard-nr", None, "nopqr"), ("sexyvoice-sz", f"{L}/wt-nowhite-sz", "stuvwxyz")]
jobs = []
for o, wt, letters in owners:
    if wt:
        for c in sorted(os.listdir(f"{wt}/assets/generated")):
            if c[0] in letters and os.path.isdir(f"{wt}/assets/generated/{c}"):
                jobs.append((o, c, f"{wt}/assets/generated/{c}"))
    else:
        out = subprocess.run(G + ["ls-tree", "--name-only", f"{NR_REF}:assets/generated/"], capture_output=True, text=True).stdout.split()
        for c in sorted(out):
            if c[0] in letters: jobs.append((o, c, "GIT"))
def run(j):
    o, c, d = j
    os.nice(10)
    tmp = None
    try:
        if d == "GIT":
            tmp = f"{OUT}/tmp/nr/{c}"; os.makedirs(tmp, exist_ok=True)
            names = subprocess.run(G + ["ls-tree", "--name-only", f"{NR_REF}:assets/generated/{c}/"], capture_output=True, text=True).stdout.split()
            for n in names:
                if n.endswith((".json", ".mp4", "_sheet.png")):
                    blob = subprocess.run(G + ["show", f"{NR_REF}:assets/generated/{c}/{n}"], capture_output=True).stdout
                    if blob.startswith(b"version https://git-lfs"):
                        blob = subprocess.run(G + ["lfs", "smudge"], input=blob, capture_output=True).stdout
                    open(f"{tmp}/{n}", "wb").write(blob)
            d = tmp
        r = F.qa(o, c, d)
        if tmp: r["dir"] = f"git {NR_REF}:assets/generated/{c} (branch f281c90, worktree removed)"
        return r
    except Exception as e:
        return {"owner": o, "clip": c, "dir": d, "verdict": "ERROR", "err": repr(e)}
    finally:
        if tmp: shutil.rmtree(tmp, ignore_errors=True)
if __name__ == "__main__":
    print(len(jobs), "clips", flush=True)
    with Pool(3) as p, open(f"{OUT}/results.jsonl", "w") as f:
        for r in p.imap_unordered(run, jobs):
            f.write(json.dumps(r) + "\n"); f.flush()
            print(r["owner"], r["clip"], r.get("verdict"), r.get("white_px"), r.get("light_rim_px"), r.get("max_pocket_any_frame"), flush=True)
