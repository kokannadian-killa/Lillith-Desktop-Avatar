import sys, glob, os, json, numpy as np
exec(open('/workspace/lillith/fluid3_work/scan.py').read().split('root = sys.argv')[0])
root=sys.argv[1]; out={}
skip={'idle_flirt_foot_tap','tail_wag','sway_dance','wave','idle_flirt_hands_behind_sway'}
for p in sorted(glob.glob(f'{root}/*/')):
    c=os.path.basename(p.rstrip('/'))
    if c in skip or not os.path.exists(f'{p}/{c}.json'): continue
    try: j,fr=frames(p)
    except Exception as e: continue
    F=[feat(f) for f in fr]; N=len(F); L=j['loop']
    d=[diff(F[i],F[i+1]) for i in range(N-1)] + ([diff(F[-1],F[0])] if L else [])
    hits=[]
    for i in range(len(d)):
        nb=[d[k%len(d)] for k in (i-1,i+1) if (0<=k<len(d)) or L]
        if d[i]>5 and nb and d[i] > 2.0*max(nb): hits.append((i,round(d[i],1),round(max(nb),1)))
        if d[i]<0.05 and 0<i<len(d)-1 and nb and min(nb)>3: hits.append((i,'dup',round(min(nb),1)))
    if hits: out[c]=hits
json.dump(out,sys.stdout,indent=0)
