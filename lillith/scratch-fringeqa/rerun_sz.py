import os, sys, json
from multiprocessing import Pool
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fringeqa as F
wt="/workspace/lillith/wt-nowhite-sz/assets/generated"
jobs=[c for c in sorted(os.listdir(wt)) if c[0] in "stuvwxyz" and os.path.isdir(f"{wt}/{c}")]
def run(c):
    os.nice(10)
    try: return F.qa("sexyvoice-sz-rerun", c, f"{wt}/{c}")
    except Exception as e: return {"clip":c,"verdict":"ERROR","err":repr(e)}
with Pool(3) as p: rs=p.map(run, jobs)
json.dump(rs, open("results_sz_rerun.json","w"), indent=1, default=str)
from collections import Counter
print(Counter(r["verdict"] for r in rs))
for r in rs:
    if r["verdict"]!="PASS": print(r.get("clip"), r["verdict"], {k:r.get(k) for k in ("worst_frame","white","rim","pocket","err") if k in r})
