import sys, json, numpy as np
from PIL import Image
from scipy import ndimage
G = '/workspace/lillith/wt-fluid3/assets/generated'
def load(c):
    j = json.load(open(f'{G}/{c}/{c}.json')); sh = np.asarray(Image.open(f'{G}/{c}/{j["sheet"]}').convert('RGBA')).copy(); return j, sh
def save(c, j, sh, note):
    Image.fromarray(sh).save(f'{G}/{c}/{j["sheet"]}', compress_level=9)
    for i in range(j['frame_count']):
        f = sh[:, i*400:(i+1)*400, 3]; ys, xs = np.where(f > 0)
        if 'bbox_per_frame' in j and len(xs): j['bbox_per_frame'][i] = [int(xs.min()), int(xs.max()), int(ys.min()), int(ys.max())]
    j['fluid_polish3_edge'] = note
    open(f'{G}/{c}/{c}.json', 'w').write(json.dumps(j, indent=2))
# event_screenshot: top viewfinder brackets in frames 0-1 are cut by the cell's top edge -> move them down 4 px
c = 'event_screenshot'; j, sh = load(c)
for i in (0, 1):
    f = sh[:, i*400:(i+1)*400]; lab, n = ndimage.label(f[..., 3] > 0)
    top = set(np.unique(lab[0][lab[0] > 0]))
    m = np.isin(lab, list(top)); ys, xs = np.where(m); print(c, i, 'components', top, 'rows', ys.min(), ys.max(), 'px', m.sum())
    assert ys.max() < 40
    moved = np.zeros_like(f); moved[4:][m[:-4]] = f[:-4][m[:-4]]
    f[m] = 0; mm = moved[..., 3] > 0; f[mm] = moved[mm]
    sh[:, i*400:(i+1)*400] = f
save(c, j, sh, 'frames 0-1: top viewfinder brackets moved down 4 px so they no longer touch the cell top edge (were cut at y=0).')
# event_brightness: sun glow cut at the cell top in frames 7-9 -> feather the glow alpha over the top 8 rows (x >= 240, away from the body)
c = 'event_brightness'; j, sh = load(c)
ramp = np.clip((np.arange(8) + 1) / 9.0, 0, 1)
for i in (6, 7, 8, 9):
    f = sh[:, i*400:(i+1)*400]
    a = f[:8, 240:, 3].astype(np.float32) * ramp[:, None]
    f[:8, 240:, 3] = a.round().astype(np.uint8); f[:8, 240:, :3][f[:8, 240:, 3] == 0] = 0
    f[0, :, :] = 0
    sh[:, i*400:(i+1)*400] = f
save(c, j, sh, 'frames 6-9: sun-icon glow feathered over the top 8 rows (x>=240) and row 0 cleared, so the glow fades out instead of being cut by the cell edge.')
