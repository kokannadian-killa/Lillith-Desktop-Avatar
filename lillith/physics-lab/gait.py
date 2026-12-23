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


def poly_mask(pts):
    """boolean (H,W) mask of a polygon (canvas px)."""
    from PIL import Image, ImageDraw
    im = Image.new("L", (W, H), 0)
    ImageDraw.Draw(im).polygon([tuple(p) for p in pts], fill=255)
    return np.asarray(im) > 127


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
        nf = near.astype(np.float32)   # hard masks: decide what leaves T (upper body) and the arm cut
        ff = far.astype(np.float32)
        # HIP SEAM (motion review 2026-10-20). (1) UNDERLAP: the leg layers start underlap_px ABOVE the cut,
        # hidden under T, so T's anti-aliased bottom edge composites over leg pixels instead of the background
        # (was a half-transparent hairline across the hip, alpha 0.50). (2) SOFT SPLIT: in the fused thigh band
        # near/far are complementary smoothstep weights across split_soft_px, so the near thigh's cut edge is
        # feathered into the far side / glute instead of a straight hard edge when it swings.
        ul = G.get("underlap_px", 0)
        soft = G.get("split_soft_px", 0.0)
        splitx = split.copy()
        splitx[max(int(y_hip) - int(ul), 0):int(y_hip)] = x0
        Sx = splitx[:, None]
        band_x = (YY >= y_hip - ul)
        keep_n = (YY >= G["far_min_y_for_x"]) | (XX <= G["near_max_x"])
        keep_f = (YY >= G["far_min_y_for_x"]) | (XX >= G["far_min_x"])
        if soft > 0:
            wn = smooth((XX - Sx + soft / 2) / soft)
            wn = np.where(YY < yg, wn, (XX > Sx).astype(np.float32))
        else:
            wn = (XX > Sx).astype(np.float32)
        nf_img = (band_x & keep_n) * wn
        # far side stays OPAQUE under the near layer's feathered edge (complementary weights composited "over"
        # do not sum to 1: 0.5 over 0.5 = 0.75 -> a see-through seam); it reaches soft/2 px past the split
        ff_img = (band_x & keep_f & (XX <= Sx + soft / 2)).astype(np.float32)
        # ARMS (Ko 2026-10-20): cut from the upper body, driven by the engine's arm angles.
        # near = her RIGHT arm (shoulder tattoo; in front of the torso, swung back on walk_right_00),
        # far  = her LEFT arm (behind the torso; only the forearm/hand right of the belly is visible).
        A = G.get("arms", {})
        self.arms = {}
        used = nf + ff
        for key in ("near", "far"):
            if key not in A:
                continue
            L = A[key]
            m = poly_mask(L["polygon"]) & solid & (used < 0.5)
            if "min_x" in L:
                m &= XX >= L["min_x"]
            mf = m.astype(np.float32)
            used = used + mf
            self.arms[key] = dict(img=img * mf[..., None], S=np.array(L["shoulder"], np.float64), E=np.array(L["elbow"], np.float64),
                                  rest=L["rest_upper_deg"], rest_fore=L["rest_forearm_deg"], r_in=L["twirl_r_in"], r_out=L["twirl_r_out"],
                                  twist_k=L.get("twist_share", 0.0))
        self.arm_cut = used - nf - ff
        self.T = img * (1 - used)[..., None]
        # drop the faint light matte fringe the background removal left around the arms (shows as a white
        # sliver once the arm swings away)
        from scipy.ndimage import binary_dilation
        ring = binary_dilation(self.arm_cut > 0.5, iterations=2) & (self.arm_cut < 0.5)
        self.T[ring & (self.T[..., 3] < 0.35)] = 0.0
        tb = A.get("near", {}).get("tail_behind")
        if tb:
            # repaint the tail strand hidden behind the near cuff/hand (distance-to-polyline mask)
            L = A["near"]
            cx, cy = L["tail_color_at"]
            col = img[int(cy), int(cx)]
            col = col / max(col[3], 1e-3)
            dmin = np.full((H, W), 1e9, np.float32)
            for (x0, y0), (x1, y1) in zip(tb[:-1], tb[1:]):
                vx, vy = x1 - x0, y1 - y0
                tt = np.clip(((XX - x0) * vx + (YY - y0) * vy) / (vx * vx + vy * vy), 0, 1)
                dmin = np.minimum(dmin, np.hypot(XX - (x0 + tt * vx), YY - (y0 + tt * vy)))
            a_ = np.clip(L["tail_behind_width"] / 2 + 0.5 - dmin, 0, 1) * (1 - self.T[..., 3])
            self.T = self.T + a_[..., None] * np.concatenate([col[:3], [1.0]])[None, None, :]
        self._init_tail(G.get("tail"))
        self.N = img * nf_img[..., None]
        F = img * ff_img[..., None]
        bt, bb = G["buttock_fade"]
        bw = (1 - smooth((YY - bt) / (bb - bt))) * ff_img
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

    def _init_tail(self, TL):
        """TAIL BEND (review 8/10: tail static while walking). The tail is cut out of T along a hand-traced
        centreline (base behind the shorts -> down behind the hand -> loop -> spade). Every pixel gets s = arclength
        fraction of its nearest centreline point (0 base .. 1 tip); the engine's tail tip offset is applied as
        D(s) = D_tip * s^bend_power, so the base stays fixed at the hip and the tip moves most (a bend, not a
        rigid rotation)."""
        self.tail = None
        if not TL:
            return
        P = np.array(TL["centerline"], np.float32)
        seg = np.diff(P, axis=0)
        L = np.hypot(seg[:, 0], seg[:, 1])
        cum = np.concatenate([[0.0], np.cumsum(L)])
        best = np.full((H, W), 1e9, np.float32)
        sfield = np.zeros((H, W), np.float32)
        for i in range(len(seg)):
            vx, vy = seg[i]
            tt = np.clip(((XX - P[i, 0]) * vx + (YY - P[i, 1]) * vy) / max(L[i] ** 2, 1e-6), 0, 1)
            d = np.hypot(XX - (P[i, 0] + tt * vx), YY - (P[i, 1] + tt * vy))
            upd = d < best
            best = np.where(upd, d, best)
            sfield = np.where(upd, (cum[i] + tt * L[i]) / cum[-1], sfield)
        width = np.where(sfield >= TL["spade_from_s"], TL["spade_width"], TL["width"])
        m = np.clip(width + 0.5 - best, 0, 1) * (XX <= TL["max_x"])
        self.T_tail = self.T * m[..., None]
        self.T = self.T * (1 - m)[..., None]
        self.tail = dict(s=sfield, p=TL["bend_power"], gain=TL["gain"], cap=TL["cap_px"],
                         tip=P[-1 - TL.get("tip_index_from_end", 0)].copy())

    def _tail_layer(self, tx, ty, bob):
        """bent tail layer for engine tail tip offset (tx, ty) px; inverse map by fixed-point iteration."""
        T = self.tail
        dx, dy = T["gain"] * tx, T["gain"] * ty
        n = math.hypot(dx, dy)
        if n > T["cap"]:
            dx, dy = dx * T["cap"] / n, dy * T["cap"] / n
        qx, qy = XX.copy(), YY - bob
        for _ in range(4):
            xi = np.clip(np.rint(qx), 0, W - 1).astype(np.int32)
            yi = np.clip(np.rint(qy), 0, H - 1).astype(np.int32)
            w = T["s"][yi, xi] ** T["p"]
            qx, qy = XX - dx * w, YY - bob - dy * w
        return self._sample(self.T_tail, qx, qy, 0), (dx, dy)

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

    def pose(self, tw, amp, phase=None, bob_in=None):
        """tw: walk time (used only if phase is None). phase: engine gait_phase (0 = RIGHT heel strike).
        bob_in: engine hip_bob_px (clamped below so planted legs still reach the ground)."""
        G = self.G
        u0 = (tw / G["cycle_s"]) % 1.0 if phase is None else phase % 1.0
        phases = {"near": u0, "far": (u0 + 0.5) % 1.0}
        # hip bob: only as high as every planted leg can still reach
        bmins = []
        for k, l in self.legs.items():
            if phases[k] < G["duty"]:
                tgt, _ = self.leg_target(l, phases[k], amp)
                bmins.append(self._hip_dy_straight(l, tgt[0] - l["H"][0]) - (l["ground_ankle_y"] - tgt[1]))  # heel-off raises the ankle -> hip may rise that much more
        b_need = max(bmins) if bmins else self.b_mid
        b_ref = max(self.b_ref * amp + self.b_mid * (1 - amp), b_need)
        bob = b_ref + G["bob_frac"] * (b_need - b_ref) if bob_in is None else bob_in
        bob = max(bob, b_need)  # never lift a planted boot off the baseline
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

    def _arm(self, a, upper_deg, fore_rel_deg, dx, bob):
        """Arm layer rotated about its shoulder (twirl ramp r_in..r_out keeps the shoulder attached), forearm
        extra-rotated about the elbow. Engine angles: + = forward (toward facing = +x on walk_right)."""
        S = a["S"]
        Sp = S + np.array([dx, bob])
        thu = -math.radians(upper_deg - a["rest"])       # screen rotation (+ = clockwise = backward)
        thf = -math.radians(fore_rel_deg - a["rest_fore"])
        Ep = Sp + rot(a["E"] - S, thu)                   # elbow in output space
        ax_u = (Ep - Sp) / max(np.linalg.norm(Ep - Sp), 1e-6)
        # 1) undo the forearm rotation (pixels beyond the elbow along the upper-arm axis)
        px, py = XX - Ep[0], YY - Ep[1]
        side = smooth(((px * ax_u[0] + py * ax_u[1]) + 3.0) / 6.0)
        c, s_ = math.cos(-thf), math.sin(-thf)
        p1x = Ep[0] + (c * px - s_ * py) * side + px * (1 - side)
        p1y = Ep[1] + (s_ * px + c * py) * side + py * (1 - side)
        # 2) undo the upper-arm twirl about the shoulder
        qx0, qy0 = p1x - Sp[0], p1y - Sp[1]
        r = np.sqrt(qx0 * qx0 + qy0 * qy0)
        w = smooth((r - a["r_in"]) / (a["r_out"] - a["r_in"]))
        ang_ = -thu * w
        c, s_ = np.cos(ang_), np.sin(ang_)
        qx = S[0] + c * qx0 - s_ * qy0
        qy = S[1] + s_ * qx0 + c * qy0
        return self._sample(a["img"], qx, qy, 0)

    def _glute(self, P, bob):
        """B (the visible buttock below the shorts) SKINNED to the near thigh (motion review: the static glute
        line detached from the swinging thigh at full back-swing): rotate about the near hip by
        glute_follow * near-thigh delta angle, weight 0 at the waistband -> 1 at glute_ramp[1]."""
        G = self.G
        k = G.get("glute_follow", 0.0)
        if k == 0.0:
            return shift_y(self.B, bob)
        y_a, y_b = G.get("glute_ramp", [212, 250])
        w = smooth((YY - bob - y_a) / (y_b - y_a))
        # both glutes overlap in a side view: one copy per thigh, union -> the silhouette stays attached to
        # whichever thigh is further back (near at its back-swing, far at its back-swing)
        out = None
        for key in ("near", "far"):
            l, Pl = self.legs[key], P["legs"][key]
            dth = (Pl["th"] - l["th0"]) * k
            Hn = Pl["H"]
            px, py = XX - Hn[0], YY - Hn[1]
            a = -dth * w
            c, s_ = np.cos(a), np.sin(a)
            qx = l["H"][0] + c * px - s_ * py
            qy = l["H"][1] + s_ * px + c * py
            g = self._sample(self.B, qx, qy, 0)
            out = g if out is None else np.maximum(out, g)  # union (max keeps the AA edge single-weight)
        return out

    def render(self, tw, amp, eng=None):
        """premultiplied RGBA frame + pose dict. eng: engine Frame values for this instant (dict with
        gait_phase, hip_bob_px, left/right_arm_deg, left/right_forearm_deg, torso_twist_deg); None = rig-only."""
        G = self.G
        if eng is not None:
            P = self.pose(tw, amp, phase=eng["gait_phase"], bob_in=eng["hip_bob_px"])
        else:
            P = self.pose(tw, amp)
        bob = P["bob"]
        y0 = int(G["hip_cut_y"] - 40)
        out = np.zeros((H, W, 4), np.float32)

        def over(dst, src):
            return src + dst * (1 - src[..., 3:4])
        # torso counter-twist (side view): upper body shears forward/back, most at the shoulders
        tw_px = (eng or {}).get("torso_twist_deg", 0.0) * G.get("twist_px_per_deg", 0.0)
        wy, sy = G.get("waist_y", 195.0), G.get("shoulder_y", 118.0)
        tshift = tw_px * smooth((wy - YY) / (wy - sy))
        T = self.T
        if abs(tw_px) > 1e-3 or abs(bob) > 1e-4:
            T = np.empty_like(self.T)
            for ch in range(4):
                T[..., ch] = map_coordinates(self.T[..., ch], [YY - bob, XX - tshift * G.get("twist_torso_share", 0.5)], order=1, mode="constant", cval=0.0)
        arms = {}
        if eng is not None:
            sides = {"near": "right", "far": "left"}  # walk_right: near = her right side
            for key, a in self.arms.items():
                sd = sides[key]
                arms[key] = self._arm(a, eng[f"{sd}_arm_deg"], eng[f"{sd}_forearm_deg"], tw_px * a["twist_k"], bob)
        else:
            for key, a in self.arms.items():
                arms[key] = self._arm(a, a["rest"], a["rest_fore"], 0.0, bob)
        far = self._leg(self.legs["far"], P["legs"]["far"], y0)
        near = self._leg(self.legs["near"], P["legs"]["near"], y0)
        if "far" in arms:
            out = arms["far"]                 # her left arm: behind everything
        out[y0:] = over(out[y0:], far)
        out = over(out, self._glute(P, bob))
        if self.tail is not None:
            # tail: over the far leg + glute (it hangs at the midline), under the near leg, torso and near hand
            tl, P["tail_d"] = self._tail_layer((eng or {}).get("tail_tip_x", 0.0), (eng or {}).get("tail_tip_y", 0.0), bob)
            out = over(out, tl)
        out[y0:] = over(out[y0:], near)
        out = over(out, T)
        if "near" in arms:
            out = over(out, arms["near"])     # her right arm: in front of torso and hip
        P["arms"] = {k: (eng or {}).get(f"{'right' if k == 'near' else 'left'}_arm_deg") for k in self.arms}
        return out, P


G_REACH = 0.995


def shift_y(img, dy):
    if abs(dy) < 1e-4:
        return img
    out = np.empty_like(img)
    for ch in range(4):
        out[..., ch] = map_coordinates(img[..., ch], [YY - dy, XX], order=1, mode="constant", cval=0.0)
    return out
