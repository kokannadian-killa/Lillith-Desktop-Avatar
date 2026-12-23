import json,os,sys,numpy as np
from PIL import Image
G='/workspace/lillith/smoke-main/assets/generated'
m=json.load(open(f'{G}/manifest.json'))
res={}
def stat(cell):
    a=cell[...,3]>=128
    if not a.any(): return None
    ys,xs=np.nonzero(a); return (xs.mean(),ys.mean(),xs.min(),xs.max(),ys.min(),ys.max(),a)
for e in m['animations']:
    c=e['name']; issues=[]; info={}
    for k in ('sheet','manifest','video'):
        if k in e and not os.path.exists(f'{G}/{e[k]}'): issues.append(f'missing {k} {e[k]}')
    if 'video' not in e: issues.append('no video entry')
    try: j=json.load(open(f"{G}/{e['manifest']}"))
    except Exception as x: issues.append(f'json {x}'); j={}
    for k in ('fps','frame_count','loop'):
        if k in j and j[k]!=e.get(k): issues.append(f'{k} manifest {e.get(k)} vs json {j[k]}')
    fd=e.get('frame_durations_ms') or j.get('frame_durations_ms')
    if fd and len(fd)!=e['frame_count']: issues.append(f'frame_durations len {len(fd)} != {e["frame_count"]}')
    try:
        s=np.array(Image.open(f"{G}/{e['sheet']}").convert('RGBA'))
    except Exception as x: issues.append(f'sheet {x}'); res[c]=(issues,info); continue
    W,H=e['frame_width'],e['frame_height']; N=e['frame_count']
    cols=s.shape[1]//W; rows=s.shape[0]//H
    if cols*rows<N or s.shape[1]%W or s.shape[0]%H: issues.append(f'sheet {s.shape[1]}x{s.shape[0]} vs {N}x{W}x{H}')
    if s.shape[0]==H and cols!=N: issues.append(f'sheet strip has {cols} cells, frame_count {N}')
    cells=[s[(i//cols)*H:(i//cols+1)*H,(i%cols)*W:(i%cols+1)*W] for i in range(min(N,cols*rows))]
    st=[stat(x) for x in cells]
    empty=[i for i,x in enumerate(st) if x is None]
    if empty: issues.append(f'empty frames {empty[:8]}')
    def step(a,b):
        if a is None or b is None: return None
        dc=np.hypot(a[0]-b[0],a[1]-b[1]); db=max(abs(a[k]-b[k]) for k in (2,3,4,5))
        iou=(a[6]&b[6]).sum()/max((a[6]|b[6]).sum(),1); return dc,db,iou
    steps=[step(st[i],st[i+1]) for i in range(len(st)-1)]
    jumps=[(i,round(x[0],1),round(x[2],2)) for i,x in enumerate(steps) if x and x[0]>12]
    gjumps=[(i,int(st[i][5]),int(st[i+1][5])) for i,x in enumerate(steps) if x and abs(st[i][5]-st[i+1][5])>12]
    if jumps: info['centroid_jumps']=jumps
    if gjumps: info['ground_jumps']=gjumps
    if e.get('loop') and len(st)>2:
        sm=step(st[-1],st[0]); inner=[x for x in steps if x]
        if sm:
            med=np.median([x[0] for x in inner]) if inner else 0; mx=max([x[0] for x in inner]) if inner else 0
            info['seam']=(round(sm[0],1),round(sm[2],2),round(med,1),round(mx,1))
            if sm[0]>12 and sm[0]>1.5*mx: issues.append(f'loop seam jump centroid {sm[0]:.1f}px (max inner {mx:.1f}) IoU {sm[2]:.2f}')
            elif sm[2]<0.5 and sm[2]<min(x[2] for x in inner)-0.1: issues.append(f'loop seam IoU {sm[2]:.2f}')
    res[c]=(issues,info,e.get('tags',[]),N,e['fps'],e.get('loop'))
json.dump(res,open('/workspace/lillith/smoke_res.json','w'),default=str)
bad=[c for c in res if res[c][0]]; print('clips',len(res),'with issues',len(bad))
for c in bad: print(c,res[c][0])
J=[c for c in res if len(res[c])>1 and res[c][1].get('centroid_jumps')]; print('centroid-jump clips',len(J))
for c in J: print(' ',c,res[c][2][:3],res[c][1]['centroid_jumps'][:5])
G2=[c for c in res if len(res[c])>1 and res[c][1].get('ground_jumps')]; print('ground-jump clips',len(G2))
for c in G2: print(' ',c,res[c][1]['ground_jumps'][:5])
