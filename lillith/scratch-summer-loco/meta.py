#!/usr/bin/env python3
"""meta.py <take> <src>: outfit-take fields in manifest.json entry + per-clip json of <take> (worktree).
Copies source timing/placement/severity fields; tags = source tags minus variant_of:*/sit_base/lounge_base,
plus seasonal, outfit:xmas, season:xmas, outfit_of:<src>."""
import sys,json
take,src=sys.argv[1:3]; OUT='xmas'
G='/workspace/lillith/wt-outfit-xmas1/assets/generated'; MP=f'{G}/manifest.json'
m=json.load(open(MP)); A={a['name']:a for a in m['animations']}
s=A[src]; e=A[take]
DROP=('variant_of:','sit_base','lounge_base')
tags=[t for t in s.get('tags',[]) if not t.startswith(DROP)]
for t in ['seasonal',f'outfit:{OUT}',f'season:{OUT}',f'outfit_of:{src}']:
  if t not in tags: tags.append(t)
e['tags']=tags
for k in ('frame_count','fps','loop','facing','severity','system','jiggle_variant','frame_durations_ms','root_motion','contact_frames','engine_springs','allure','body_anchor_x','anchor','baseline_y'):
  if k in s: e[k]=s[k]
  elif k in e and k in ('severity','system','jiggle_variant','frame_durations_ms','root_motion','contact_frames','engine_springs','allure'): del e[k]
e['season']=OUT; e['outfit']=OUT
raw=open(MP).read(); ind=len(raw.split('\n')[1])-len(raw.split('\n')[1].lstrip())
open(MP,'w').write(json.dumps(m,indent=ind,ensure_ascii=False)+'\n')
sj=json.load(open(f'{G}/{src}/{src}.json')); tj=json.load(open(f'{G}/{take}/{take}.json'))
for k in ('seat_y','seat_x_range','feet_lowest_y','frame_durations_ms','loop','fps','facing','severity','system','jiggle_variant','root_motion','contact_frames'):
  if k in sj: tj[k]=sj[k]
tj['tags']=tags; tj['season']=OUT; tj['outfit']=OUT; tj['outfit_of']=src
tj['notes']=(f'Christmas outfit take of {src} (outfit_of): same move redrawn in the xmas Santa bikini, '
  f'Grok Imagine I2V from an xmas edit of {src}\'s source still, frames picked to match {src}\'s pose phase/timing; '
  'drawn in place of the source clip while outfit xmas is worn. Matte with LILLITH_WHITE_TRIM=1 (white fur).')
json.dump(tj,open(f'{G}/{take}/{take}.json','w'),indent=2,ensure_ascii=False)
print(take,'tags',tags,'fields copied')
