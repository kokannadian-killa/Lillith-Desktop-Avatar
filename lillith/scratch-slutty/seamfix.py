# seamfix.py <clipdir> [n]: crossfade the last n frames toward frame 0 (premultiplied), repack MP4
import sys, json, subprocess, numpy as np
from PIL import Image
d=sys.argv[1].rstrip('/'); n=int(sys.argv[2]) if len(sys.argv)>2 else 5; c=d.split('/')[-1]
p=f'{d}/{c}_sheet.png'; s=np.asarray(Image.open(p).convert('RGBA')).astype(np.float32)/255
W=400; F=s.shape[1]//W; fr=[s[:,i*W:(i+1)*W] for i in range(F)]
def pm(a): b=a.copy(); b[...,:3]*=b[...,3:]; return b
def un(b): a=b.copy(); al=a[...,3:]; a[...,:3]=np.where(al>1e-4,a[...,:3]/np.maximum(al,1e-4),0); return a
f0=pm(fr[0])
for k in range(n):
    i=F-n+k; t=(k+1)/(n+1)
    fr[i]=un((1-t)*pm(fr[i])+t*f0)
out=np.concatenate(fr,1); Image.fromarray((np.clip(out,0,1)*255+0.5).astype(np.uint8)).save(p)
crf=json.load(open(f'{d}/{c}.json')).get('video',{}).get('crf',16)
subprocess.run([sys.executable,'/workspace/lillith/wt-slutty-poses/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest','/workspace/lillith/wt-slutty-poses/assets/generated/manifest.json'],check=True)
