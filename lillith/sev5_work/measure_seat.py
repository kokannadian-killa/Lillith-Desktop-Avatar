#!/usr/bin/env python3
"""Measure seat_y / seat_x_range / feet_lowest_y from a 400xN sheet or frames dir."""
import json, sys, os
from pathlib import Path
import numpy as np
from PIL import Image

def measure_frame(arr):
    # arr HxWx4
    a = arr[:,:,3] > 32
    if not a.any():
        return None
    ys, xs = np.where(a)
    # seat approx: densest horizontal band in upper-mid body - use hands/thighs band around y 200-280
    # Better: for perched character, seat is near the y of the widest opaque row in mid body
    h = arr.shape[0]
    row_counts = a.sum(axis=1)
    # search band 180..300 for max width (thighs on ledge)
    band = row_counts[180:301]
    seat_y = 180 + int(band.argmax())
    # x range of opaque at seat_y +/- 2
    band_mask = a[max(0,seat_y-2):seat_y+3].any(axis=0)
    xs2 = np.where(band_mask)[0]
    seat_x = [int(xs2.min()), int(xs2.max())] if len(xs2) else [0,0]
    feet = int(ys.max())
    return seat_y, seat_x, feet

def main(clip):
    v2 = Path(os.environ.get('LILLITH_V2','/workspace/lillith/assets/generated_v2'))/clip
    frames = sorted((v2/'frames').glob('*.png')) if (v2/'frames').exists() else []
    if not frames:
        sheet = v2/f'{clip}_sheet.png'
        im = np.array(Image.open(sheet))
        # horizontal strip of 400x400 cells
        n = im.shape[1]//400
        frames_arr = [im[:, i*400:(i+1)*400] for i in range(n)]
    else:
        frames_arr = [np.array(Image.open(f)) for f in frames]
    seats=[]; feet=[]; xr=[]
    for fr in frames_arr:
        if fr.shape[2]==3:
            # add alpha from nonwhite
            a = (~((fr[:,:,0]>250)&(fr[:,:,1]>250)&(fr[:,:,2]>250))).astype(np.uint8)*255
            fr = np.dstack([fr,a])
        m = measure_frame(fr)
        if m:
            seats.append(m[0]); xr.append(m[1]); feet.append(m[2])
    # use median seat_y, union-ish x range from mid frames, max feet
    import statistics
    seat_y = int(statistics.median(seats))
    # x range: percentiles of min/max
    xmins=sorted(x[0] for x in xr); xmaxs=sorted(x[1] for x in xr)
    seat_x=[xmins[len(xmins)//4], xmaxs[3*len(xmaxs)//4]]
    feet_y=int(max(feet))
    print(json.dumps({'clip':clip,'seat_y':seat_y,'seat_x_range':seat_x,'feet_lowest_y':feet_y,'n':len(frames_arr)}))
    jp=v2/f'{clip}.json'
    j=json.load(open(jp))
    j['seat_y']=seat_y; j['seat_x_range']=seat_x; j['feet_lowest_y']=feet_y
    json.dump(j, open(jp,'w'), indent=1)

if __name__=='__main__':
    main(sys.argv[1])
