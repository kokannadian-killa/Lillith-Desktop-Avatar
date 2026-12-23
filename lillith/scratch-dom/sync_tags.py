#!/usr/bin/env python3
"""sync_tags.py clip... : copy tags / allure / idle_variant / engine_springs from manifest_v2 into the worktree manifest.json."""
import json, sys
V2='/workspace/lillith/assets/generated_v2'; man='/workspace/lillith/wt-dom-clips/assets/generated/manifest.json'
m2={a['name']:a for a in json.load(open(f'{V2}/manifest_v2.json'))['animations']}
m=json.load(open(man))
for a in m['animations']:
    if a['name'] in sys.argv[1:]:
        s=m2[a['name']]
        for k in ('tags','allure','idle_variant','engine_springs'):
            if k in s: a[k]=s[k]
            else: a.pop(k,None)
        print(a['name'], a['tags'], 'idle_variant' in a)
open(man,'w').write(json.dumps(m,indent=1)+'\n')
