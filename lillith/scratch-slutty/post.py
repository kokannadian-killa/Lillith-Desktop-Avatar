"""post.py: manifest tags/fields for batch 17 clips present in the wt manifest."""
import json, numpy as np
from PIL import Image
W='/workspace/lillith/wt-slutty-poses/assets/generated'; man=f'{W}/manifest.json'
m=json.load(open(man)); by={a['name']:a for a in m['animations']}
def tag(n,*t):
    if n in by: by[n]['tags']=sorted(set(by[n].get('tags',[])+list(t)))
for n in ['hip_sway_slow','come_hither_crawl','taskbar_lounge_lie','kneel_sit_back_beckon','dom_throne_lean']:
    if n in by: tag(n,'allure','baked_motion'); by[n]['allure']=True
tag('dom_throne_lean','dom')
if 'hip_sway_slow' in by: tag('hip_sway_slow','variant_of:idle','idle_variant'); by['hip_sway_slow']['idle_variant']=True
if 'taskbar_lounge_lie' in by:
    e=by['taskbar_lounge_lie']; im=np.asarray(Image.open(f'{W}/taskbar_lounge_lie/taskbar_lounge_lie_sheet.png'))[...,3]
    N=im.shape[1]//400; cells=[im[:,i*400:(i+1)*400]>128 for i in range(N)]
    u=np.any(cells,axis=0); ys,xs=np.nonzero(u)
    low=int(ys.max())
    # torso/hip contact band: columns that touch within 6 px of the lowest row in every frame
    band=np.all([c[low-6:low+1].any(0) for c in cells],axis=0); bx=np.nonzero(band)[0]
    e['seat_y']=low; e['seat_x_range']=[int(bx.min()),int(bx.max())] if len(bx) else [int(xs.min()),int(xs.max())]
    e['feet_lowest_y']=low; e['facing']='side (lying on her side along the bottom edge, head left)'
    for k in ('seat_y','seat_x_range','feet_lowest_y'):
        jp=f'{W}/taskbar_lounge_lie/taskbar_lounge_lie.json'; j=json.load(open(jp)); j.update({k:e[k] for k in ('seat_y','seat_x_range','feet_lowest_y','facing')}); json.dump(j,open(jp,'w'),indent=2)
    print('lie fields',e['seat_y'],e['seat_x_range'])
open(man,'w').write(json.dumps(m,indent=1)+'\n'); print('ok', [n for n in by if n in ('hip_sway_slow','dom_throne_lean','kneel_sit_back_beckon','taskbar_lounge_lie','come_hither_crawl')])
