#!/usr/bin/env python3
"""newmeta.py <clip> <severity> <notes>: tags/fields for the new xmas idle-variant clips (not outfit_of takes)."""
import sys,json
c,sev,notes=sys.argv[1],int(sys.argv[2]),sys.argv[3]
G='/workspace/lillith/wt-outfit-xmas1/assets/generated'; MP=f'{G}/manifest.json'
raw=open(MP).read(); ind=len(raw.split('\n')[1])-len(raw.split('\n')[1].lstrip())
m=json.load(open(MP)); e=next(a for a in m['animations'] if a['name']==c)
tags=sorted(set(['baked_motion','idle_variant','variant_of:idle','seasonal','season:xmas','outfit:xmas',f'severity:{sev}']))
e.update(tags=tags,severity=sev,system=False,season='xmas',outfit='xmas',facing='front',loop=True); e.pop('allure',None)
open(MP,'w').write(json.dumps(m,indent=ind,ensure_ascii=False)+'\n')
jp=f'{G}/{c}/{c}.json'; j=json.load(open(jp)); j.update(tags=tags,severity=sev,system=False,season='xmas',outfit='xmas',notes=notes); j.pop('allure',None)
json.dump(j,open(jp,'w'),indent=2,ensure_ascii=False); print(c,tags)
