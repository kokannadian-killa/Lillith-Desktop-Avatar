"""post19.py: manifest tags/fields for batch 19 clips present in the wt manifest (+ per-clip json)."""
import json
W='/workspace/lillith/wt-poses-19/assets/generated'; man=f'{W}/manifest.json'
m=json.load(open(man)); by={a['name']:a for a in m['animations']}
NAMES=['lean_doorframe_smolder','kiss_mark_on_glass','dom_snap_kneel_order','finger_walk_on_glass']
def setj(n, **kv):
    by[n].update(kv); jp=f'{W}/{n}/{n}.json'; j=json.load(open(jp)); j.update(kv); json.dump(j,open(jp,"w"),indent=2)
def tag(n,*t):
    if n in by: setj(n, tags=sorted(set(by[n].get('tags',[])+list(t))))
for n in NAMES:
    if n in by: tag(n,'allure','baked_motion'); setj(n, allure=True)
if 'dom_snap_kneel_order' in by: tag('dom_snap_kneel_order','dom')
if 'lean_doorframe_smolder' in by: tag('lean_doorframe_smolder','variant_of:idle','idle_variant'); setj('lean_doorframe_smolder', idle_variant=True)
open(man,'w').write(json.dumps(m,indent=1)+'\n'); print('ok', [x for x in NAMES if x in by])
