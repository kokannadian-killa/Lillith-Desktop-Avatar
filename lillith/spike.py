import json,numpy as np
from PIL import Image
G='/workspace/lillith/smoke-main/assets/generated'
m=json.load(open(f'{G}/manifest.json'))
res=json.load(open('/workspace/lillith/smoke_res.json'))
out=[]
for e in m['animations']:
    c=e['name']
    s=np.array(Image.open(f"{G}/{e['sheet']}"))[...,3]>=128; W=e['frame_width']; N=e['frame_count']
    if s.shape[0]!=e['frame_height']: continue
    fr=[s[:,i*W:(i+1)*W] for i in range(N)]
    iou=lambda a,b:(a&b).sum()/max((a|b).sum(),1)
    for i in range(1,N-1):
        a,b,c2=fr[i-1],fr[i],fr[i+1]
        ac=iou(a,c2); ab=iou(a,b); bc=iou(b,c2)
        if ac-max(ab,bc)>0.12 and min(ab,bc)<0.8: out.append((c,i,round(ab,2),round(bc,2),round(ac,2)))
for o in out: print(o)
# worst seams
se=[(c,v[1]['seam']) for c,v in res.items() if len(v)>1 and 'seam' in v[1]]
se.sort(key=lambda x:-x[1][0]/max(x[1][3],1)); print('worst seams (seam_px,iou,med,max)'); [print(' ',x) for x in se[:10]]
