"""rimfix.py clip [rounds]: colour-decontaminate fringeqa light-rim px (pale backdrop-tinted edge colour) by replacing
their RGB with the nearest solid interior colour (alpha kept, no art erased); opaque white backdrop pockets -> alpha 0.
Masks come from the MP4-decoded frames (what fringeqa/the app see); fixes go into the sheet, then repack."""
import sys, json, subprocess, numpy as np
from PIL import Image
from scipy import ndimage as nd
WT='/workspace/lillith/wt-outfit-xmas1'
sys.path.insert(0,'/workspace/lillith/scratch-fringeqa'); import fringeqa as F
c=sys.argv[1]; R=int(sys.argv[2]) if len(sys.argv)>2 else 2; d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'
def repack():
    js=json.load(open(f'{d}/{c}.json')); v=js.get('video'); crf=v.get('crf',16) if isinstance(v,dict) else 16
    subprocess.run([sys.executable,f'{WT}/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest',f'{WT}/assets/generated/manifest.json'],check=True,capture_output=True)
for r in range(R):
    im=np.array(Image.open(p).convert('RGBA')); log={}
    for i,pk in F.frames_mp4(f'{d}/{c}.mp4',400,400):
        col,araw,a,P=F.unpack(pk,400); w,nrim,snap,white,halo,per=F.analyse(col,araw,a,P,None)
        if not halo.any() and not white.any(): continue
        cell=im[:,i*400:(i+1)*400]; ca=cell[...,3].astype(int)
        d2=nd.distance_transform_edt(ca>0); ref=(ca>=247)&(d2>=5)
        if not ref.any(): continue
        _,(ry,rx)=nd.distance_transform_edt(~ref,return_indices=True)
        m=nd.binary_dilation(halo|white)&(ca>0)
        nw=(cell[...,:3].min(-1)>=236)&(np.ptp(cell[...,:3].astype(int),-1)<=12)&(ca>=128)
        pocket=m&nw&~nd.binary_erosion(ca>0,iterations=4)
        cell[m,:3]=cell[ry[m],rx[m],:3]
        cell[pocket,3]=0
        log[i]=int(m.sum())
    if not log: break
    Image.fromarray(im,'RGBA').save(p,optimize=True); repack(); print(c,'round',r,'rim px recoloured',sum(log.values()),'frames',len(log))
