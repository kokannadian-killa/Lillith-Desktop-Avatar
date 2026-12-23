"""light-edge px (white_edge mask) in given frames: RGB := median of nearby opaque, non-light px (7x7..15x15); alpha untouched."""
import sys,json,numpy as np;from PIL import Image
sys.path.insert(0,'/workspace/lillith/wt-polish-thirsty1/tools/video-pipeline');import white_edge as we
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-thirsty1/assets/generated';c=sys.argv[1];sp=f'{G}/{c}/{c}_sheet.png'
S=np.asarray(Image.open(sp).convert('RGBA')).copy();fx={}
for i in map(int,sys.argv[2:]):
    f=S[:,i*400:i*400+400];m=we.light_edge_mask(f);ok=(f[...,3]>=250)&(f[...,:3].min(-1)<200)
    for y,x in zip(*np.nonzero(m)):
        for r in (3,5,7):
            w=ok[max(0,y-r):y+r+1,max(0,x-r):x+r+1]
            if w.sum()>=4: f[y,x,:3]=np.median(f[max(0,y-r):y+r+1,max(0,x-r):x+r+1,:3][w],0).astype(np.uint8);break
    fx[i]=int(m.sum());print(i,'fixed',m.sum(),'left',we.light_edge_mask(f).sum())
Image.fromarray(S).save(sp,compress_level=9);json.dump(fx,open(f'edge2_{c}.json','w'))
