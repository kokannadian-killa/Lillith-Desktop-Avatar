#!/usr/bin/env python3
"""Procedural ALTERNATING two-leg walk gait for the walk_right preview.

Why: walk_right ships 14 Grok frames, but in a side view both thigh-highs are the same pink and every
frame keeps the same silhouette (front foot screen-right, back foot screen-left), and step B reuses
step A's passing pose, so on screen it reads as ONE leg pumping in place (user: "the walk is only
moving her right leg"; "it needs to alternate"). The spring layer cannot fix leg art, so the walk is
now RIGGED from one source frame (walk_right_00, contact pose with the clearest leg separation):

  layers (source frame, 400x400 canvas):
    T  upper body: shorts and up + hand + tail   (drawn last, covers the hip joints)
    N  NEAR leg (her right leg, harness/garter)   (two-bone rig, drawn over F)
    B  far buttock, static, feathered             (hides the far thigh's pivot)
    F  FAR leg (her left leg), slightly darkened  (two-bone rig, drawn first) -> depth cue
  each leg: thigh (twirl about the hip: angle ramps in over r_in..r_out so the hip never tears) ->
    shin (rigid about the knee) -> boot (rigid about the ankle, own pitch). Joints come from 2-bone
    IK toward an ankle target; the knee always bends forward.
  gait (per leg, phase u in [0,1), the two legs 0.5 apart = 180 deg OUT OF PHASE):
    stance u<duty : ankle slides LINEARLY from +stride to -stride under the hip (constant ground
                    speed); boot flat on the baseline; last heel_off of stance = heel rises about the toe
    swing  u>=duty: ankle eases back to +stride, lifted by lift*sin(pi*s) (knee flexes), toe-down
                    mid-swing, toe-up at heel strike
  hips: x FIXED (in-place walk, like the desktop companion whose window carries the travel);
        y = small bob = highest at mid-stance, lowest at double support, computed from the
        stance leg's reach so the planted boot never leaves (or sinks below) the baseline.
  ground: dashes scroll at exactly the stance speed, so the planted boot is stationary relative to
          the ground (no ice-skating read).
Footfalls: near leg heel strike at u=0 (t = start + k*cycle), far leg at +cycle/2 -> matches the
driver's cycle-derived footfalls (footfalls_per_cycle = 2), so the chest/hair jiggle lands on contact.
"""
import math
import numpy as np
from scipy.ndimage import map_coordinates

W = H = 400
YY, XX = np.mgrid[0:H, 0:W].astype(np.float32)


def smooth(x):
    x = np.clip(x, 0.0, 1.0)
    return x * x * (3 - 2 * x)


def rot(v, a):
    c, s = math.cos(a), math.sin(a)
    return np.array([c * v[0] - s * v[1], s * v[0] + c * v[1]])


def ang(v):
    return math.atan2(v[1], v[0])


def _runs(row):
    xs = np.where(row)[0]
    if len(xs) == 0:
        return []
    out, s, p = [], xs[0], xs[0]
    for x in xs[1:]:
        if x > p + 1:
            out.append((s, p)); s = x
        p = x
    out.append((s, p))
    return out


class GaitRig:
    def __init__(self, img, G):
        """img: premultiplied float RGBA (H,W,4) of walk_right_00. G: physics.toml [render.gait]."""
        self.G = G
        a = img[..., 3]
        solid = a > 0.15
        y_hip = G["hip_cut_y"]
        # near/far split: straight line through the fused thigh band, then the gap between the legs
        split = np.full(H, 1e9, np.float32)
        x0, x1 = G["split_line"]  # x at y_hip, x at split_gap_from
        yg = G["split_gap_from"]
        for y in range(H):
            if y < y_hip:
                continue
            if y < yg:
                split[y] = x0 + (x1 - x0) * (y - y_hip) / (yg - y_hip)
                continue
            rr = [r for r in _runs(solid[y, 120:340]) if r[1] - r[0] >= 1]
            if len(rr) >= 2:
                gaps = [(rr[i + 1][0] - rr[i][1], (rr[i][1] + rr[i + 1][0]) / 2) for i in range(len(rr) - 1)]
                split[y] = 120 + max(gaps)[1]
            else:
                split[y] = split[y - 1]
        S = split[:, None]
        legband = YY >= y_hip
        near = legband & (XX > S) & ((YY >= G["far_min_y_for_x"]) | (XX <= G["near_max_x"]))  # keep the near hand out
        far = legband & (XX <= S) & ((YY >= G["far_min_y_for_x"]) | (XX >= G["far_min_x"]))
        self.split = split
        nf = near.astype(np.float32)
        ff = far.astype(np.float32)
        self.T = img * (1 - nf - ff)[..., None]
        self.N = img * nf[..., None]
        F = img * ff[..., None]
        bt, bb = G["buttock_fade"]
        bw = (1 - smooth((YY - bt) / (bb - bt))) * ff
        self.B = img * bw[..., None]
        d0, d1 = G["far_dark_ramp"]
        dk = 1 - (1 - G["far_darken"]) * smooth((YY - d0) / (d1 - d0))
        F = F.copy()
        F[..., :3] *= dk[..., None]
        self.F = F
        self.legs = {}
        for key, img_l in (("near", self.N), ("far", self.F)):
            L = G[key]
            Hs, Ks, As = (np.array(L[k], np.float64) for k in ("hip", "knee", "ankle"))
            l1, l2 = np.linalg.norm(Ks - Hs), np.linalg.norm(As - Ks)
            # sole offset below the ankle once the boot is rotated FLAT (pitch 0)
            m = img_l[..., 3] > 0.3
            ys, xs = np.where(m & (YY > As[1] - G["boot_above_ankle"]))
            pr = -math.radians(L["rest_pitch_deg"])
            rel = np.stack([xs - As[0], ys - As[1]], 1)
            c, s = math.cos(pr), math.sin(pr)
            ry = s * rel[:, 0] + c * rel[:, 1]
            rx = c * rel[:, 0] - s * rel[:, 1]
            sole = float(np.percentile(ry, 99.5))
            toe = np.array([float(np.percentile(rx, 99.0)), sole])
            self.legs[key] = dict(img=img_l, H=Hs, K=Ks, A=As, l1=l1, l2=l2, L=l1 + l2,
                                  th0=ang(Ks - Hs), sh0=ang(As - Ks), rest_pitch=math.radians(L["rest_pitch_deg"]),
                                  sole=sole, toe=toe, ground_ankle_y=G["ground_y"] - sole)
        # SYMMETRY: the two legs were measured off one drawing and differ by a few px in reach (far leg
        # shorter + its hip lower). Unequal reach = unequal hip bob per step = a limp. Stretch the far shin
        # (along its axis only) so both legs have the same slack between hip height and planted ankle.
        slack = {k: l["L"] - (l["ground_ankle_y"] - l["H"][1]) for k, l in self.legs.items()}
        for k, l in self.legs.items():
            e = slack["near"] - slack[k]
            l["shin_f"] = (l["l2"] + e) / l["l2"]
            l["l2_eff"] = l["l2"] + e
            l["L"] = l["l1"] + l["l2_eff"]
        st = G["stride_px"]
        # reach is measured from each leg's OWN hip x (the two hips are 14 px apart on the drawing)
        self.b_ref = max(self._hip_dy_straight(l, G["center_dx"] + sg * st) for l in self.legs.values() for sg in (-1, 1))
        self.b_mid = max(self._hip_dy_straight(l, G["center_dx"]) for l in self.legs.values())
        self.speed = 2 * st / (G["duty"] * G["cycle_s"])  # ground speed of a planted ankle, px/s at amp 1

    def _hip_dy_straight(self, l, dx):
        r = G_REACH * l["L"]
        return (l["ground_ankle_y"] - math.sqrt(max(r * r - dx * dx, 1.0))) - l["H"][1]

    # ------------------------------------------------------------ kinematics
    def leg_target(self, l, u, amp):
        """ankle target (x,y) on the canvas and boot pitch (rad, +=heel up) for phase u."""
        G = self.G
        st = G["stride_px"] * amp
        duty, ho = G["duty"], G["heel_off"]
        xc = l["H"][0] + G["center_dx"]  # each leg's stance is centred under its OWN hip -> symmetric steps
        gy = l["ground_ankle_y"]
        if u < duty:
            k = u / duty
            ax = xc + st - 2 * st * k
            ay = gy
            pitch = 0.0
            hs = (k - (1 - ho)) / ho  # heel-off: rotate about the toe so the toe stays planted
            if hs > 0:
                pitch = math.radians(G["toeoff_pitch_deg"]) * amp * smooth(hs)
                hk0 = (1 - ho) * duty
            k0 = min(k / G["strike_settle"], 1.0)
            pitch += math.radians(G["strike_pitch_deg"]) * amp * (1 - smooth(k0))  # toe-up at strike -> flat
            if pitch > 0:
                toe_flat = np.array([ax, ay]) + l["toe"]
                a = toe_flat - rot(l["toe"], pitch)
                ax, ay = a
            return np.array([ax, ay]), pitch
        s = (u - duty) / (1 - duty)
        e = float(smooth(np.array(s)))
        # start where heel-off left the ankle (toe pivot), end at heel strike
        p_start = math.radians(G["toeoff_pitch_deg"]) * amp
        start_flat = np.array([xc - st, gy])
        start = start_flat + l["toe"] - rot(l["toe"], p_start)
        end = np.array([xc + st, gy])
        pos = start + (end - start) * e
        pos[1] -= G["lift_px"] * amp * math.sin(math.pi * s)
        pitch = (p_start * (1 - smooth(np.array(s / 0.5))) + math.radians(G["swing_pitch_deg"]) * amp * math.sin(math.pi * s)
                 + math.radians(G["strike_pitch_deg"]) * amp * smooth(np.array((s - 0.6) / 0.4)))
        return pos, float(pitch)

    def pose(self, tw, amp):
        G = self.G
        u0 = (tw / G["cycle_s"]) % 1.0
        phases = {"near": u0, "far": (u0 + 0.5) % 1.0}
        # hip bob: only as high as every planted leg can still reach
        bmins = []
        for k, l in self.legs.items():
            if phases[k] < G["duty"]:
                tgt, _ = self.leg_target(l, phases[k], amp)
                bmins.append(self._hip_dy_straight(l, tgt[0] - l["H"][0]) - (l["ground_ankle_y"] - tgt[1]))  # heel-off raises the ankle -> hip may rise that much more
        b_need = max(bmins) if bmins else self.b_mid
        b_ref = max(self.b_ref * amp + self.b_mid * (1 - amp), b_need)
        bob = b_ref + G["bob_frac"] * (b_need - b_ref)
        bob = max(bob, b_need)
        out = {"bob": bob, "phases": phases, "legs": {}}
        for k, l in self.legs.items():
            tgt, pitch = self.leg_target(l, phases[k], amp)
            Hn = l["H"] + np.array([0.0, bob])
            d = tgt - Hn
            dist = min(np.linalg.norm(d), 0.9995 * l["L"])
            phi = ang(d)
            ca = (l["l1"] ** 2 + dist ** 2 - l["l2_eff"] ** 2) / (2 * l["l1"] * dist)
            alpha = math.acos(max(-1.0, min(1.0, ca)))
            th = phi - alpha  # knee forward (+x)
            Kn = Hn + l["l1"] * np.array([math.cos(th), math.sin(th)])
            sh = ang(tgt - Kn) if np.linalg.norm(tgt - Kn) > 1e-3 else th
            An = Kn + l["l2_eff"] * np.array([math.cos(sh), math.sin(sh)])
            out["legs"][k] = dict(H=Hn, K=Kn, A=An, th=th, sh=sh, pitch=pitch, target=tgt,
                                  stance=phases[k] < G["duty"])
        return out

    # ------------------------------------------------------------ rendering
    @staticmethod
    def _sample(img, sx, sy, y0):
        out = np.empty(sx.shape + (4,), np.float32)
        for ch in range(4):
            out[..., ch] = map_coordinates(img[..., ch], [sy, sx], order=1, mode="constant", cval=0.0)
        return out

    def _leg(self, l, P, y0):
        G = self.G
        X, Y = XX[y0:], YY[y0:]
        layers = []
        # thigh: twirl about the hip, angle ramps 0 -> dth over r_in..r_out (radius preserved = exact inverse)
        dth = P["th"] - l["th0"]
        px, py = X - P["H"][0], Y - P["H"][1]
        r = np.sqrt(px * px + py * py)
        w = smooth((r - G["twirl_r_in"]) / (G["twirl_r_out"] - G["twirl_r_in"]))
        a = -dth * w
        c, s = np.cos(a), np.sin(a)
        qx = l["H"][0] + c * px - s * py
        qy = l["H"][1] + s * px + c * py
        ax_t = (l["K"] - l["H"]) / l["l1"]
        proj = (qx - l["K"][0]) * ax_t[0] + (qy - l["K"][1]) * ax_t[1]
        m = 1 - smooth((proj - G["thigh_past_knee"]) / 3.0)
        layers.append((qx, qy, m))
        # shin: rigid about the knee (+ optional along-axis stretch, see SYMMETRY above)
        dsh = P["sh"] - l["sh0"]
        c, s = math.cos(-dsh), math.sin(-dsh)
        px, py = X - P["K"][0], Y - P["K"][1]
        vx = c * px - s * py
        vy = s * px + c * py
        ax_s = (l["A"] - l["K"]) / l["l2"]
        tt = vx * ax_s[0] + vy * ax_s[1]
        tt2 = tt / l["shin_f"] - tt
        qx = l["K"][0] + vx + tt2 * ax_s[0]
        qy = l["K"][1] + vy + tt2 * ax_s[1]
        pk = (qx - l["K"][0]) * ax_s[0] + (qy - l["K"][1]) * ax_s[1]
        pa = (qx - l["A"][0]) * ax_s[0] + (qy - l["A"][1]) * ax_s[1]
        m = smooth((pk + G["shin_above_knee"]) / 3.0) * (1 - smooth((pa + G["boot_above_ankle"] - 3) / 3.0))
        layers.append((qx, qy, m))
        # boot: rigid about the ankle, absolute pitch (rest pitch removed)
        dft = P["pitch"] - l["rest_pitch"]
        c, s = math.cos(-dft), math.sin(-dft)
        px, py = X - P["A"][0], Y - P["A"][1]
        qx = l["A"][0] + c * px - s * py
        qy = l["A"][1] + s * px + c * py
        pa = (qx - l["A"][0]) * ax_s[0] + (qy - l["A"][1]) * ax_s[1]
        m = smooth((pa + G["boot_above_ankle"]) / 3.0)
        layers.append((qx, qy, m))
        acc = np.zeros(X.shape + (4,), np.float32)
        for qx, qy, m in layers:
            seg = self._sample(l["img"], qx, qy, y0) * m[..., None].astype(np.float32)
            acc = seg + acc * (1 - seg[..., 3:4])
        return acc

    def render(self, tw, amp):
        """premultiplied RGBA frame + pose dict (bob, joints, phases)."""
        P = self.pose(tw, amp)
        bob = P["bob"]
        y0 = int(self.G["hip_cut_y"] - 40)
        out = np.zeros((H, W, 4), np.float32)
        def over(dst, src):
            return src + dst * (1 - src[..., 3:4])
        far = self._leg(self.legs["far"], P["legs"]["far"], y0)
        near = self._leg(self.legs["near"], P["legs"]["near"], y0)
        out[y0:] = far
        out = over(out, shift_y(self.B, bob))
        out[y0:] = over(out[y0:], near)
        out = over(out, shift_y(self.T, bob))
        return out, P


G_REACH = 0.995


def shift_y(img, dy):
    if abs(dy) < 1e-4:
        return img
    out = np.empty_like(img)
    for ch in range(4):
        out[..., ch] = map_coordinates(img[..., ch], [YY - dy, XX], order=1, mode="constant", cval=0.0)
    return out
