#!/usr/bin/env python3
"""alias.py: xmas__idle = alias of xmas__idle_a, modelled on main's idle -> idle_a entry."""
import json,copy
MP='/workspace/lillith/wt-outfit-xmas1/assets/generated/manifest.json'
raw=open(MP).read(); ind=len(raw.split('\n')[1])-len(raw.split('\n')[1].lstrip())
m=json.load(open(MP)); A={a['name']:a for a in m['animations']}
src=A['idle']; t=A['xmas__idle_a']
e=copy.deepcopy(t); e['name']='xmas__idle'; e['alias_of']='xmas__idle_a'
tags=[x for x in src.get('tags',[]) if not x.startswith(('variant_of:','sit_base','lounge_base'))]
for x in ['seasonal','outfit:xmas','season:xmas','outfit_of:idle']:
  if x not in tags: tags.append(x)
e['tags']=tags
for k in ('severity','system','jiggle_variant'):
  if k in src: e[k]=src[k]
  else: e.pop(k,None)
if 'xmas__idle' in A: m['animations'][m['animations'].index(A['xmas__idle'])]=e
else: m['animations'].insert(m['animations'].index(t)+1,e)
open(MP,'w').write(json.dumps(m,indent=ind,ensure_ascii=False)+'\n'); print(json.dumps(e))
