"""Motion-compensated in-between of two straight-alpha RGBA frames (400x400). Returns straight RGBA uint8."""
import numpy as np, cv2
def _pm(f):
    a = f[..., 3:4].astype(np.float32) / 255
    return np.concatenate([f[..., :3].astype(np.float32) * a, f[..., 3:4].astype(np.float32)], -1)
def _gray(p):  # premultiplied luminance + alpha cue, on dark bg
    g = (0.3 * p[..., 0] + 0.59 * p[..., 1] + 0.11 * p[..., 2]) * 0.7 + p[..., 3] * 0.3
    return np.clip(g, 0, 255).astype(np.uint8)
_dis = None
def flow(a, b):
    global _dis
    if _dis is None:
        _dis = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_ULTRAFAST + 2)  # MEDIUM
        _dis.setFinestScale(0)
    return _dis.calc(_gray(a), _gray(b), None)
def warp(p, fl, t):
    h, w = p.shape[:2]; gx, gy = np.meshgrid(np.arange(w, dtype=np.float32), np.arange(h, dtype=np.float32))
    return cv2.remap(p, gx + fl[..., 0] * t, gy + fl[..., 1] * t, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT, borderValue=0)
def inbetween(f0, f1, t=0.5):
    p0, p1 = _pm(f0), _pm(f1)
    # backward warps: sample frame0 at x - t*F10?  use symmetric approx: F01 from 0->1, F10 from 1->0
    f01 = flow(p0, p1); f10 = flow(p1, p0)
    w0 = warp(p0, f10, t)        # pixel x at time t came from x + t*F10 in frame 0 (approx)
    w1 = warp(p1, f01, 1 - t)
    p = (1 - t) * w0 + t * w1
    a = np.clip(p[..., 3], 0, 255)
    rgb = np.where(a[..., None] > 0.5, p[..., :3] / np.maximum(a[..., None], 1e-3) * 255, 0)
    out = np.dstack([np.clip(rgb, 0, 255), a]).round().astype(np.uint8)
    out[..., :3][out[..., 3] == 0] = 0
    return out
