import json, os
from PIL import Image, ImageDraw, ImageFont
OUT = os.path.dirname(os.path.abspath(__file__))
R = [json.loads(l) for l in open(f"{OUT}/results.jsonl")]
def verdict(r):
    if r.get("verdict") == "ERROR": return "ERROR"
    w, rim, p = r["max_white_any_frame"], r["max_light_rim_any_frame"], r["max_pocket_any_frame"]
    if w > 8 or p > 24 or rim > 80: return "FAIL"
    if w >= 4 or p > 8 or rim > 50: return "WARN"
    return "PASS"
for r in R: r["verdict"] = verdict(r)
json.dump(R, open(f"{OUT}/results_final.json", "w"), indent=1)
order = ["polish", "newbot-gm", "wizard-nr", "sexyvoice-sz"]
try:
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", 13)
    big = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 18)
except Exception:
    font = big = ImageFont.load_default()
col_w, row_h = 470, 16
rows = {o: sorted([r for r in R if r["owner"] == o], key=lambda r: ({"FAIL": 0, "ERROR": 0, "WARN": 1, "PASS": 2}[r.get("verdict", "ERROR")], r["clip"])) for o in order}
maxn = max(len(v) for v in rows.values())
fails = [r for o in order for r in rows[o] if r.get("verdict") == "FAIL" and os.path.exists(f"{OUT}/thumbs/{r['owner']}__{r['clip']}.png")]
tw = 160; per_row = (col_w * 4) // (tw + 6)
th_rows = (len(fails) + per_row - 1) // per_row
H = 110 + maxn * row_h + 40 + th_rows * (tw + 22) + 20
im = Image.new("RGB", (col_w * 4, H), (16, 16, 16)); d = ImageDraw.Draw(im)
d.text((10, 8), "Lillith white-fringe QA (decoded MP4, video.rs snap <=3->0 >=251->255, premultiplied) over #101010 / #00ff66 / #ff00aa", font=big, fill=(240, 240, 240))
d.text((10, 34), "FAIL (any sampled frame, her body only, 400px cell): >8 white edge px (ring<=3px, straight min>=215 sat<=25, composite lifts >=48 over bg & >=32 over inner; incl. alpha 251-254 white) OR >24 px opaque white pocket OR >80 px pale rim", font=font, fill=(200, 200, 200))
d.text((10, 52), "WARN: 4-8 white px, pocket 9-24, or rim 51-80.   cols: verdict clip  white/rim/pocket (max over sampled frames)  worst-frame   (* = not cleaned / sha mismatch, L = locked perch clip)", font=font, fill=(200, 200, 200))
C = {"FAIL": (255, 80, 80), "WARN": (255, 200, 60), "PASS": (90, 220, 120), "ERROR": (255, 0, 255)}
locked = {"cleavage_beckon", "chest_press_tease", "arch_trace", "blend_drag_held_to_perch_sit", "perch_sit"}
for k, o in enumerate(order):
    x = 10 + k * col_w; v = rows[o]
    nf = sum(r.get("verdict") == "FAIL" for r in v); nw = sum(r.get("verdict") == "WARN" for r in v); npz = sum(r.get("verdict") == "PASS" for r in v)
    d.text((x, 76), f"{o}: {len(v)} clips  F{nf} W{nw} P{npz}", font=big, fill=(240, 240, 240))
    for i, r in enumerate(v):
        flag = ("L" if r["clip"] in locked else "") + ("*" if not r.get("cleaned", True) else "")
        t = f"{r.get('verdict','ERR')[:4]:4} {r['clip'][:28]:28}{flag:2} {r.get('max_white_any_frame','-')}/{r.get('max_light_rim_any_frame','-')}/{r.get('max_pocket_any_frame','-')} f{r.get('worst_frame','-')}"
        d.text((x, 104 + i * row_h), t, font=font, fill=C.get(r.get("verdict", "ERROR"), (255, 0, 255)))
y0 = 110 + maxn * row_h + 20
d.text((10, y0), "FAIL worst frames over #101010 (red = flagged px, yellow box = crop in fails/<owner>/)", font=big, fill=(240, 240, 240))
for i, r in enumerate(fails):
    x = 10 + (i % per_row) * (tw + 6); y = y0 + 28 + (i // per_row) * (tw + 22)
    t = Image.open(f"{OUT}/thumbs/{r['owner']}__{r['clip']}.png").resize((tw, tw)); im.paste(t, (x, y))
    d.text((x, y + tw + 2), f"{r['owner'][:6]}:{r['clip'][:15]}", font=font, fill=(230, 230, 230))
im.save(f"{OUT}/summary.png", optimize=True)
print(im.size)
