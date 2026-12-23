"""fix_mp4_edge.py <clip>: zero sheet alpha (1px dilated) where the MP4-decoded frame's light_edge_mask fires in frames over FRAME_MAX-2, repack."""
import sys, json, subprocess, numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/scratch-slutty/mc/tools/video-pipeline'); import white_edge as we
sys.path.insert(0,'/workspace/lillith/scratch-fringeqa'); import fringeqa as F
WT='/workspace/lillith/wt-poses-20'; c=sys.argv[1]; d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'
im=np.array(Image.open(p).convert('RGBA')); fixed=[]
for i,pk in F.frames_mp4(f'{d}/{c}.mp4',400,400):
    col,araw,a,P=F.unpack(pk,400); m=we.light_edge_mask(np.dstack([col,araw]).astype(np.uint8))
    if m.sum()>we.FRAME_MAX-2:
        cell=im[:,i*400:(i+1)*400]; cell[nd.binary_dilation(m)&(cell[...,3]<255),3]=0; cell[m,3]=0; fixed.append((i,int(m.sum())))
Image.fromarray(im,'RGBA').save(p,optimize=True); print(c,'mp4-edge fixed',fixed)
if fixed:
    js=json.load(open(f'{d}/{c}.json')); v=js.get('video'); crf=v.get('crf',16) if isinstance(v,dict) else 16
    subprocess.run([sys.executable,f'{WT}/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest',f'{WT}/assets/generated/manifest.json'],check=True,capture_output=True)
