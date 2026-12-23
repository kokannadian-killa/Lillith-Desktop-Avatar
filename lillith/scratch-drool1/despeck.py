# despeck.py clip [--dry]: drop detached non-edge-touching pieces (>3px from main body, alpha>16) e.g. tail tips whose motion-blurred shaft the matte lost; repack mp4
import sys,json,subprocess,numpy as np
from PIL import Image
from scipy import ndimage as nd
WT='/workspace/lillith/wt-drool1'; c=sys.argv[1]; dry='--dry' in sys.argv
d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'
im=np.array(Image.open(p).convert('RGBA')); N=im.shape[1]//400; S8=np.ones((3,3),bool); log={}
for k in range(N):
    cell=im[:,k*400:(k+1)*400]; a=cell[...,3]; lab,n=nd.label(a>8,S8)
    if n<2: continue
    sz=nd.sum(np.ones(lab.shape),lab,range(1,n+1)); big=int(np.argmax(sz))+1; dist=nd.distance_transform_edt(lab!=big)
    for i in range(1,n+1):
        if i==big: continue
        m=lab==i
        if dist[m].min()>3 and a[m].max()>16:
            ys,xs=np.nonzero(m)
            if xs.min()==0 or xs.max()==399 or ys.min()==0: print(k,'edge-touching piece kept',int(m.sum())); continue
            mm=nd.binary_dilation(m,S8,iterations=2)&(lab!=big); cell[mm]=0; log[k]=log.get(k,0)+int(m.sum())
print(c,'despeck removed',log)
if not dry and log:
    Image.fromarray(im).save(p)
    js=json.load(open(f'{d}/{c}.json')); v=js.get('video'); crf=v.get('crf',16) if isinstance(v,dict) else 16
    subprocess.run([sys.executable,f'{WT}/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest',f'{WT}/assets/generated/manifest.json'],check=True,capture_output=True); print('repacked')
