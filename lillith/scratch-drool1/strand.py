"""strand.py: physics + renderer for the code-drawn clear drool strand (thirsty_pant_drool_lean).
Simulated in SOURCE px (1280x720 chain frames), mapped per output frame through zoom_tease's transform."""
import json, numpy as np, cv2
S_DIR = '/workspace/lillith/scratch-drool1'
NOD = 18
K_GROW0, K_GROW1 = 6, 24        # strand descends from lower lip to cleavage
K_THIN0, K_BREAK, K_GONE = 138, 152, 166
BREAK_NODE = 7
CORR = {96: (0, 0), 104: (-6, 0), 112: (-6, 0), 120: (0, 0)}   # hand-marked cleavage corrections (src px)

def ss(u): u = min(max(u, 0.0), 1.0); return u * u * (3 - 2 * u)

def endpoints():
    T = json.load(open(f'{S_DIR}/track.json')); lip = np.array(T['lip'], float); clv = np.array(T['clv'], float)
    ks = sorted(CORR); n = len(lip); off = np.zeros((n, 2))
    for k in range(n):
        if ks[0] <= k <= ks[-1]:
            j = max(i for i in range(len(ks)) if ks[i] <= k); j2 = min(j + 1, len(ks) - 1)
            a, b = ks[j], ks[j2]; u = 0 if b == a else (k - a) / (b - a)
            off[k] = (1 - u) * np.array(CORR[a]) + u * np.array(CORR[b])
    clv = clv + off
    lip = lip + np.array([0.0, 2.5])          # mouth line -> lower-lip edge
    # light temporal smoothing (cyclic) to kill tracker jitter
    def sm(p):
        q = np.r_[p[-2:], p, p[:2]]; w = np.array([1, 4, 6, 4, 1], float) / 16
        return np.stack([np.convolve(q[:, d], w, 'valid') for d in range(2)], 1)
    return sm(lip), sm(clv)

def simulate():
    """returns per output frame: list of polylines [(pts Nx2 src px, width_scale N, alpha_scale N)]"""
    lip, clv = endpoints(); n = len(lip); SUB = 8; G = 0.5 / SUB ** 2; DAMP = 0.985
    x = np.linspace(lip[0], clv[0], NOD); xp = x.copy(); out = []
    broken = False; up = lo = None
    for k in range(n):
        res = []
        for s in range(SUB):
            t = k + (s + 1) / SUB
            a = lip[min(k, n - 1)] + (lip[min(k + 1, n - 1)] - lip[min(k, n - 1)]) * (s + 1) / SUB
            b = clv[min(k, n - 1)] + (clv[min(k + 1, n - 1)] - clv[min(k, n - 1)]) * (s + 1) / SUB
            sway = np.array([0.012 * np.sin(2 * np.pi * t / 30.0) + 0.006 * np.sin(2 * np.pi * t / 11.0), 0]) / SUB ** 2 * 8
            if not broken:
                u = ss((t - K_GROW0) / (K_GROW1 - K_GROW0)); tip = a + u * (b - a)
                d = np.linalg.norm(tip - a); rest = max(d * 1.015, 0.5) / (NOD - 1)
                v = (x - xp) * DAMP; xp = x.copy(); x = x + v + np.array([0, G]) + sway
                if t <= K_GROW0: x = np.repeat(a[None], NOD, 0); xp = x.copy()
                for it in range(60 if t < K_GROW1 + 4 else 25):
                    x[0] = a; x[-1] = tip
                    dd = x[1:] - x[:-1]; L = np.linalg.norm(dd, axis=1, keepdims=True) + 1e-6
                    corr = 0.5 * (L - rest) / L * dd; x[:-1] += corr; x[1:] -= corr
                x[0] = a; x[-1] = tip
                if t >= K_BREAK:
                    broken = True
                    up = [x[:BREAK_NODE + 1].copy(), xp[:BREAK_NODE + 1].copy(), np.linalg.norm(x[1] - x[0])]
                    lo = [x[BREAK_NODE:].copy(), xp[BREAK_NODE:].copy(), np.linalg.norm(x[1] - x[0])]
            else:
                f = ss((t - K_BREAK) / (K_GONE - 2 - K_BREAK))
                for part, pin, pin_end in ((up, a, 0), (lo, b, -1)):
                    px, pp, r0 = part; r = r0 * (1 - f) + 1e-3
                    v = (px - pp) * 0.96; part[1] = px.copy(); px = px + v + np.array([0, G])
                    for it in range(20):
                        px[pin_end] = pin
                        dd = px[1:] - px[:-1]; L = np.linalg.norm(dd, axis=1, keepdims=True) + 1e-6
                        corr = 0.5 * (L - r) / L * dd; px[:-1] += corr; px[1:] -= corr
                    px[pin_end] = pin; part[0] = px
        if k < K_GROW0:
            out.append([])
        elif not broken:
            m = np.ones(NOD); al = np.ones(NOD)
            u = ss((k + 1 - K_GROW0) / (K_GROW1 - K_GROW0))
            if u < 1:  # free tip tapers, no droplet
                m = np.linspace(1.0, 0.35, NOD)
            if k >= K_THIN0:   # neck thinning around the break point
                th = ss((k - K_THIN0) / (K_BREAK - K_THIN0)); g = np.exp(-((np.arange(NOD) - BREAK_NODE) / 2.2) ** 2)
                m = m * (1 - 0.55 * th * g)
            m = m * np.r_[np.linspace(0.6, 1, 3), np.ones(NOD - 6), np.linspace(1, 0.75, 3)]  # thin where it meets lip / skin
            out.append([(x.copy(), m, al)])
        else:
            f = ss((k + 1 - K_BREAK) / (K_GONE - K_BREAK))
            if f >= 1: out.append([]); continue
            pu = up[0]; pl = lo[0]
            out.append([(pu.copy(), np.linspace(0.8, 0.3, len(pu)) * (1 - 0.5 * f), np.full(len(pu), 1 - f)),
                        (pl.copy(), np.linspace(0.3, 0.8, len(pl)) * (1 - 0.5 * f), np.full(len(pl), 1 - f))])
    return out

def render(rgba, polys, s, o, SS=4, core_src_w=1.1, a_core=0.36, a_hi=0.58):
    """composite strand polylines (src px) onto straight-alpha RGBA uint8 canvas via p_c = s*p + o"""
    H, W = rgba.shape[:2]
    if not polys: return rgba
    cov_c = np.zeros((H * SS, W * SS), np.float32); cov_h = np.zeros_like(cov_c); cov_e = np.zeros_like(cov_c)
    wc = max(core_src_w * s, 0.95)  # canvas px, >= ~1 px at normal framing, ~1.7 px at full zoom
    for pts, wsc, asc in polys:
        P = (pts * s + o) * SS
        # smooth polyline with Catmull-Rom (x4) for AA curves
        Q = []; Wq = []; Aq = []
        Pp = np.r_[P[:1], P, P[-1:]]
        for i in range(1, len(Pp) - 2):
            p0, p1, p2, p3 = Pp[i - 1], Pp[i], Pp[i + 1], Pp[i + 2]
            for tt in np.linspace(0, 1, 5)[:-1]:
                t2, t3 = tt * tt, tt * tt * tt
                Q.append(0.5 * ((2 * p1) + (-p0 + p2) * tt + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2 + (-p0 + 3 * p1 - 3 * p2 + p3) * t3))
                j = i - 1; Wq.append(wsc[j] * (1 - tt) + wsc[min(j + 1, len(wsc) - 1)] * tt); Aq.append(asc[j] * (1 - tt) + asc[min(j + 1, len(asc) - 1)] * tt)
        Q.append(P[-1]); Wq.append(wsc[-1]); Aq.append(asc[-1]); Q = np.array(Q)
        for i in range(len(Q) - 1):
            w = wc * SS * 0.5 * (Wq[i] + Wq[i + 1]); aa = 0.5 * (Aq[i] + Aq[i + 1])
            p1 = tuple(np.round(Q[i] * 16).astype(int)); p2 = tuple(np.round(Q[i + 1] * 16).astype(int))
            seg = np.zeros_like(cov_c); cv2.line(seg, p1, p2, 1.0, max(1, int(round(w))), cv2.LINE_AA, 4); np.maximum(cov_c, seg * aa, out=cov_c)
            # highlight: thin line offset to upper-left (light from top-left)
            d = Q[i + 1] - Q[i]; nrm = np.array([-d[1], d[0]]) / (np.linalg.norm(d) + 1e-6)
            if nrm[0] > 0: nrm = -nrm
            off = nrm * w * 0.18
            h1 = tuple(np.round((Q[i] + off) * 16).astype(int)); h2 = tuple(np.round((Q[i + 1] + off) * 16).astype(int))
            seg = np.zeros_like(cov_c); cv2.line(seg, h1, h2, 1.0, max(1, int(round(w * 0.38))), cv2.LINE_AA, 4)
            gl = 0.55 + 0.45 * np.sin(i * 0.21 + 0.7) ** 2   # glossy variation along the strand
            np.maximum(cov_h, seg * aa * gl, out=cov_h)
            # faint refraction edge (slightly darker rim, opposite side)
            e1 = tuple(np.round((Q[i] - off * 1.6) * 16).astype(int)); e2 = tuple(np.round((Q[i + 1] - off * 1.6) * 16).astype(int))
            seg = np.zeros_like(cov_c); cv2.line(seg, e1, e2, 1.0, max(1, int(round(w * 0.3))), cv2.LINE_AA, 4); np.maximum(cov_e, seg * aa, out=cov_e)
    ds = lambda c: cv2.resize(c, (W, H), interpolation=cv2.INTER_AREA)
    cc, ch, ce = ds(cov_c), ds(cov_h), ds(cov_e)
    out = rgba.astype(np.float32) / 255; rgb = out[..., :3]; al = out[..., 3:]
    def over(col, a):
        nonlocal rgb, al
        a = a[..., None]; na = a + al * (1 - a)
        rgb = np.where(na > 1e-5, (np.array(col, np.float32) / 255 * a + rgb * al * (1 - a)) / np.maximum(na, 1e-5), 0); al = na
    over((228, 236, 250), cc * a_core)          # clear cool body of the strand
    over((150, 140, 165), ce * 0.12)            # faint refraction rim
    over((255, 255, 255), ch * a_hi)            # glossy highlight line
    res = np.dstack([rgb, al]); return np.clip(np.round(res * 255), 0, 255).astype(np.uint8)
