"""post18.py: manifest tags/fields for batch 18 clips present in the wt manifest (+ per-clip json)."""
import json, numpy as np
from PIL import Image
W='/workspace/lillith/wt-poses-18/assets/generated'; man=f'{W}/manifest.json'
m=json.load(open(man)); by={a['name']:a for a in m['animations']}
NAMES=['leg_cross_slow_sit','hair_twirl_lip_bite','tail_heart_wink','trace_heart_on_glass','dom_chin_tilt_summon']
def setj(n, **kv):
    by[n].update(kv); jp=f'{W}/{n}/{n}.json'; j=json.load(open(jp)); j.update(kv); json.dump(j,open(jp,"w"),indent=2)
def tag(n,*t):
    if n in by: setj(n, tags=sorted(set(by[n].get('tags',[])+list(t))))
for n in NAMES:
    if n in by: tag(n,'allure','baked_motion'); setj(n, allure=True)
if 'dom_chin_tilt_summon' in by: tag('dom_chin_tilt_summon','dom')
if 'hair_twirl_lip_bite' in by: tag('hair_twirl_lip_bite','variant_of:idle','idle_variant'); setj('hair_twirl_lip_bite', idle_variant=True)
n='leg_cross_slow_sit'
if n in by:
    im=np.asarray(Image.open(f'{W}/{n}/{n}_sheet.png'))[...,3]; N=im.shape[1]//400
    cells=[im[:,i*400:(i+1)*400]>128 for i in range(N)]
    seats=[]; xl=[]; xr=[]
    for c in cells:
        rows=range(150,330); spans=[(y,c[y].sum()) for y in rows]; wmax=max(s for _,s in spans)
        ys=[y for y,s in spans if s>=0.8*wmax]; y=max(ys); seats.append(y)
        r=c[y-6]; xs=np.nonzero(r)[0]
        # opaque run containing x=200
        if r[200]:
            l=200
            while l>0 and r[l-1]: l-=1
            rr=200
            while rr<399 and r[rr+1]: rr+=1
            xl.append(l); xr.append(rr)
    feet=max(int(np.nonzero(c.any(1))[0].max()) for c in cells)
    seat_y=int(np.median(seats)); rng=[int(np.percentile(xl,5)),int(np.percentile(xr,95))] if xl else None
    tag(n,'sit_base')
    setj(n, seat_y=seat_y, seat_x_range=rng, feet_lowest_y=feet, facing='front (seated on an edge, legs crossed)')
    print('seat', seat_y, 'p10-p90', np.percentile(seats,10), np.percentile(seats,90), rng, feet)
open(man,'w').write(json.dumps(m,indent=1)+'\n'); print('ok', [x for x in NAMES if x in by])
