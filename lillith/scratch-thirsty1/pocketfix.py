import sys,subprocess,numpy as np
from PIL import Image
from scipy import ndimage as nd
WT='/workspace/lillith/wt-thirsty1'; c=sys.argv[1]; d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'
sys.path.insert(0,f'{WT}/tools/video-pipeline'); import white_edge as we
im=np.array(Image.open(p).convert('RGBA')); N=im.shape[1]//400; log={}
for k in range(N):
    cell=im[:,k*400:(k+1)*400]; m=we.pocket_mask(cell)
    if m.any():
        m=nd.binary_dilation(m,iterations=1); cell[...,3][m]=0; log[k]=int(m.sum())
print(c,'pocket fixes',log)
if log:
    Image.fromarray(im,'RGBA').save(p,optimize=True)
    crf=sys.argv[2] if len(sys.argv)>2 else None
