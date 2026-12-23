"""fix_light_edge.py <clip_dir>: zero alpha on white_edge.light_edge_mask pixels in frames over FRAME_MAX, then repack MP4."""
import sys, json, subprocess, numpy as np
from PIL import Image
sys.path.insert(0,'/workspace/lillith/scratch-slutty/mc/tools/video-pipeline'); import white_edge as we
d=sys.argv[1].rstrip('/'); c=d.split('/')[-1]; p=f'{d}/{c}_sheet.png'
im=np.array(Image.open(p).convert('RGBA')); N=im.shape[1]//400; fixed=[]
for i in range(N):
    cell=im[:,i*400:(i+1)*400]
    for _ in range(3):
        m=we.light_edge_mask(cell)
        if m.sum()<=we.FRAME_MAX-2: break
        cell[m,3]=0; fixed.append(i)
    im[:,i*400:(i+1)*400]=cell
Image.fromarray(im,'RGBA').save(p,optimize=True)
print(c,'fixed frames',sorted(set(fixed)))
if fixed:
    jp=f'{d}/{c}.json'; js=json.load(open(jp)); crf=js.get('video',{}).get('crf',16) if isinstance(js.get('video'),dict) else 16
    subprocess.run([sys.executable,'/workspace/lillith/wt-slutty-poses/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest','/workspace/lillith/wt-slutty-poses/assets/generated/manifest.json'],check=True)
