#!/usr/bin/env python3
"""fluid-polish-3 QA: index-mapped regress (protect.check on original frames), inserted-frame sanity,
enclosed opaque near-white blob count (blobdet equivalent), cell-edge touch. usage: qa3.py base clip..."""
import sys, os, json, subprocess
import numpy as np
from PIL import Image
from scipy import ndimage as nd
WT = '/workspace/lillith/wt-fluid3'; sys.path.insert(0, WT + '/tools/matte-clean')
import protect
S8 = np.ones((3, 3), bool); CACHE = '/workspace/lillith/fluid3_work/rgcache'
def base_sheet(base, c):
    p = f'{CACHE}/{base}_{c}.png'
    if not os.path.exists(p):
        ptr = subprocess.run(['git', '-C', WT, 'show', f'{base}:assets/generated/{c}/{c}_sheet.png'], capture_output=True, check=True).stdout
        open(p, 'wb').write(subprocess.run(['git', '-C', WT, 'lfs', 'smudge'], input=ptr, capture_output=True, check=True).stdout)
    return np.asarray(Image.open(p).convert('RGBA'))
def cells(S): return [S[:400, i*400:(i+1)*400] for i in range(S.shape[1]//400)]
def blobs(c):
    """enclosed backdrop-white blobs (protect._backdrop, which already drops skin/highlight rims), >= 6 px, not within 3 px of clear"""
    W = protect._backdrop(c) & (c[..., 3] >= 200)
    near = nd.binary_dilation(c[..., 3] < 128, S8, iterations=3)
    lab, n = nd.label(W, S8)
    if not n: return 0
    sz = nd.sum(W, lab, range(1, n+1)); touch = nd.maximum(near, lab, range(1, n+1))
    return int(((sz >= 6) & (touch == 0)).sum())
def ss_move(f):
    """same transform edgefix.py applied to event_screenshot frames 0-1 (top-edge components moved down 4 px)"""
    f = f.copy(); lab, n = nd.label(f[..., 3] > 0); top = set(np.unique(lab[0][lab[0] > 0])); m = np.isin(lab, list(top))
    mv = np.zeros_like(f); mv[4:][m[:-4]] = f[:-4][m[:-4]]; f[m] = 0; mm = mv[..., 3] > 0; f[mm] = mv[mm]; return f
def ncomp(c):
    _, sz = protect._comps(c[..., 3].astype(np.int32)); return int((sz >= protect.MIN_COMP).sum())
def seethru(c):
    op = c[..., 3] >= 128; return int((nd.binary_fill_holes(op) & ~op).sum())
def edge(c):
    a = c[..., 3] > 0; return int(a[0].sum() + a[:, 0].sum() + a[:, -1].sum())
def shift(c, dx):
    o = np.zeros_like(c)
    if dx < 0: o[:, :dx] = c[:, -dx:]
    elif dx > 0: o[:, dx:] = c[:, :-dx]
    else: o = c.copy()
    return o
base = sys.argv[1]; out = {}
for c in sys.argv[2:]:
    j = json.load(open(f'{WT}/assets/generated/{c}/{c}.json'))
    O = cells(base_sheet(base, c)); N = cells(np.asarray(Image.open(f'{WT}/assets/generated/{c}/{c}_sheet.png').convert('RGBA')))
    fp = j.get('fluid_polish3'); pos = list(range(len(O)))
    if fp:
        after = fp['inserted_after_original']; k = (fp['frame_count_from_to'][1] - fp['frame_count_from_to'][0]) // len(after)
        p = 0; pos = []
        for i in range(len(O)):
            pos.append(p); p += 1 + (k if i in after else 0)
        assert p == len(N), (c, p, len(N))
    dx = {int(a): b for a, b in (j.get('fluid_polish3_replace') or {}).get('dx_per_frame', {}).items()}
    tot = dict(lost=0, lost_px=0, hole_px=0, comp_drop=0, eaten_px=0, bad=[]); bl_new = []; ins_bad = []
    origset = set(pos)
    for i, o in enumerate(O):
        oo = shift(o, dx[i]) if i in dx else (ss_move(o) if c == 'event_screenshot' and i in (0, 1) else o)
        st = protect.check(oo, N[pos[i]])
        for kk in ('lost', 'lost_px', 'hole_px', 'comp_drop', 'eaten_px'): tot[kk] += st[kk]
        if protect.bad(st): tot['bad'].append(i)
        if blobs(N[pos[i]]) > blobs(o): bl_new.append(('orig', i, blobs(o), blobs(N[pos[i]])))
    for q in range(len(N)):
        if q in origset: continue
        a = max(x for x in pos if x < q); b = min([x for x in pos if x > q] or [a])
        nb = [N[a], N[b]]
        if ncomp(N[q]) < min(ncomp(x) for x in nb): ins_bad.append(('comps', q))
        if seethru(N[q]) > max(seethru(x) for x in nb) + protect.HOLE_FLAG: ins_bad.append(('seethru', q, seethru(N[q]), [seethru(x) for x in nb]))
        if blobs(N[q]) > max(blobs(x) for x in nb): bl_new.append(('ins', q, [blobs(x) for x in nb], blobs(N[q])))
    out[c] = dict(frames=[len(O), len(N)], regress=tot, inserted_issues=ins_bad, new_blobs=bl_new,
                  edge_touch_before=sum(edge(o) for o in O), edge_touch_after=sum(edge(n) for n in N))
    r = out[c]; print(f"{c:<32} {len(O)}->{len(N)} lost {tot['lost']} holes {tot['hole_px']} comp_drop {tot['comp_drop']} eaten {tot['eaten_px']} bad {tot['bad']} ins_issues {len(ins_bad)} new_blobs {len(bl_new)} edge {r['edge_touch_before']}->{r['edge_touch_after']}", flush=True)
json.dump(out, open('/workspace/lillith/fluid3_work/qa3.json', 'w'), indent=1, default=str)
