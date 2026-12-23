#!/usr/bin/env python3
"""reg_from_v2.py clip... : copy json+sheet from generated_v2 into the worktree, upsert the manifest_v2 entry
(minus frames/) into assets/generated/manifest.json, then pack_mp4 (sets entry.video)."""
import json, os, shutil, subprocess, sys
V2='/workspace/lillith/assets/generated_v2'; WT='/workspace/lillith/wt-dom-clips'; G=f'{WT}/assets/generated'
m2={a['name']:a for a in json.load(open(f'{V2}/manifest_v2.json'))['animations']}
man=f'{G}/manifest.json'
for c in sys.argv[1:]:
    os.makedirs(f'{G}/{c}', exist_ok=True)
    for f in (f'{c}.json', f'{c}_sheet.png'): shutil.copy2(f'{V2}/{c}/{f}', f'{G}/{c}/{f}')
    m=json.load(open(man)); e=dict(m2[c]); e.pop('frames', None)
    old=next((a for a in m['animations'] if a['name']==c), None)
    if old: e = {**old, **e}; m['animations'][m['animations'].index(old)] = e
    else: m['animations'].append(e)
    open(man,'w').write(json.dumps(m, indent=1)+'\n')
    subprocess.run([sys.executable, f'{WT}/tools/video-pipeline/pack_mp4.py', f'{G}/{c}', '--crf', '16', '--manifest', man, '--force'], check=True)
    print('registered', c)
