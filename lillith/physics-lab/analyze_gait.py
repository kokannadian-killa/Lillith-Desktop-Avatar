#!/usr/bin/env python3
"""Gait/arm/step-jiggle metrics from out/walk_bounce.csv (engine trace, 120 Hz)."""
import csv, json, sys
import numpy as np
rows = list(csv.DictReader(open(sys.argv[1] if len(sys.argv) > 1 else "out/walk_bounce.csv")))
c = {k: np.array([float(r[k]) for r in rows]) for k in rows[0] if k != "mood"}
t = c["t"]
full = (t >= 2.25) & (t < 6.4)  # steady walking (after ramp-in, before stop)
res = {}
for side in ["left", "right"]:
    a, f = c[f"{side}_arm_deg"][full], c[f"{side}_leg_fwd"][full]
    res[f"{side}_arm_range_deg"] = [round(float(a.min()), 2), round(float(a.max()), 2)]
    res[f"{side}_arm_vs_same_leg_corr"] = round(float(np.corrcoef(a, f)[0, 1]), 3)
    # lag: shift (s) maximising -corr
    best = max(range(0, 60), key=lambda k: -np.corrcoef(c[f"{side}_arm_deg"][full][k:], c[f"{side}_leg_fwd"][full][:len(a) - k])[0, 1])
    res[f"{side}_arm_trail_s"] = round(best / 120, 3)
    fa = c[f"{side}_forearm_deg"][full]
    res[f"{side}_forearm_rel_range_deg"] = [round(float(fa.min()), 2), round(float(fa.max()), 2)]
res["arm_L_vs_R_corr"] = round(float(np.corrcoef(c["left_arm_deg"][full], c["right_arm_deg"][full])[0, 1]), 3)
tw = c["torso_twist_deg"][full]
res["twist_range_deg"] = [round(float(tw.min()), 2), round(float(tw.max()), 2)]
res["hip_bob_range_px"] = [round(float(c["hip_bob_px"][full].min()), 2), round(float(c["hip_bob_px"][full].max()), 2)]
hs = [(round(float(t[i]), 3), "R" if c["heel_strike"][i] == 2 else "L") for i in np.where(c["heel_strike"] > 0)[0]]
res["heel_strikes"] = hs
# per-step peaks: chest/pigtails max |x - local mean| inside each step window
steps = [h[0] for h in hs if 2.0 <= h[0] < 6.4]
pk = []
for a, b in zip(steps[:-1], steps[1:]):
    w = (t >= a) & (t < b)
    ch, pg = c["chest"][w], c["pigtails"][w]
    pk.append(dict(t=a, chest_max=round(float(ch.max()), 2), chest_min=round(float(ch.min()), 2), pig_p2p=round(float(pg.max() - pg.min()), 2),
                   pig_mean=round(float(pg.mean()), 2), tail_x_p2p=round(float(np.ptp(c["tail_tip_x"][w])), 2)))
res["per_step"] = pk
res["chest_abs_max_walk_px"] = round(float(np.abs(c["chest"][(t > 0.5) & (t < 7)]).max()), 2)
# settle after stop (Motion::Idle at 6.5): time until |arm|,|forearm| < 0.5 deg and stay
for k in ["left_arm_deg", "right_arm_deg", "left_forearm_deg", "right_forearm_deg", "torso_twist_deg"]:
    after = t >= 6.5
    big = np.where(after & (np.abs(c[k]) >= 0.5))[0]
    res[f"settle_{k}_s"] = round(float(t[big[-1]] - 6.5), 3) if len(big) else 0.0
ch_after = c["chest"][t >= 6.5]
res["chest_after_stop_range_px"] = [round(float(ch_after.min()), 2), round(float(ch_after.max()), 2)]
json.dump(res, open("out/gait_metrics.json", "w"), indent=1)
for k, v in res.items():
    if k != "per_step":
        print(f"{k}: {v}")
print("per-step:")
for p in pk:
    print("  ", p)
