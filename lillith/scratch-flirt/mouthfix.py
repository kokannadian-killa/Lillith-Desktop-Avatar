"""mouthfix.py clip [--dry]: face-zoom clips: white teeth got keyed as backdrop -> enclosed (semi-)transparent pockets
inside the face. Fill pockets (a<200, not connected to the outer background) whose centroid lies near the mouth's
predicted canvas position (zoom path from the clip json), with teeth colour; then repack the mp4."""
import sys,json,subprocess,os,numpy as np
from PIL import Image
from scipy import ndimage as nd
WT='/workspace/lillith/wt-flirt'; c=sys.argv[1]; dry='--dry' in sys.argv; d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'
js=json.load(open(f'{d}/{c}.json')); z=js['cleavage_zoom']; Z=z['zoom_per_frame']; zmax=z['zmax']
C=np.array(z['focus_canvas_xy']); T=np.array(z['target_canvas_xy']); D=np.array([15.0,26.0])/zmax
FR=[int(x) for x in os.environ.get("MF_FRAMES","").split(",") if x]
im=np.array(Image.open(p).convert('RGBA')); N=im.shape[1]//400; log={}
for i in range(N):
    zi=Z[i]
    if zi<1.6 or (FR and i not in FR): continue
    e=(zi-1)/(zmax-1); M=C+e*(T-C)+zi*D; R=16*zi/zmax*1.0+10
    cell=im[:,i*400:(i+1)*400]; a=cell[...,3]
    tr=a<200; lab,n=nd.label(tr); outer=set(np.unique(np.r_[lab[0],lab[-1],lab[:,0],lab[:,-1]]))-{0}
    tot=0
    for k in range(1,n+1):
        if k in outer: continue
        m=lab==k; s=int(m.sum())
        if s>900: continue
        ys,xs=np.nonzero(m)
        if np.hypot(xs.mean()-M[0],ys.mean()-M[1])>R: continue
        cell[m,:3]=(238,234,230); cell[m,3]=255; tot+=s
    if tot: log[i]=tot
print(c,'mouthfix',log)
if not dry and log:
    Image.fromarray(im).save(p)
    v=js.get('video'); crf=v.get('crf',16) if isinstance(v,dict) else 16
    subprocess.run([sys.executable,f'{WT}/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest',f'{WT}/assets/generated/manifest.json'],check=True,capture_output=True)
