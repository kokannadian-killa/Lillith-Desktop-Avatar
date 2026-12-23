"""recolour white_edge light-edge px (straight colour, alpha untouched) from the nearest solid interior, only in frames this branch changed."""
import sys, json, numpy as np; from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-thirsty1/tools/video-pipeline'); import white_edge as we
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; log={}
for c in sys.argv[2:]:
    sp=f'{G}/{c}/{c}_sheet.png'; S=np.asarray(Image.open(sp).convert('RGBA')).copy(); O=np.asarray(Image.open(f'orig_{c}.png').convert('RGBA')); n=S.shape[1]//400; fx={}
    for i in range(n):
        cur=S[:,i*400:(i+1)*400]
        if (cur==O[:,i*400:(i+1)*400]).all(): continue
        m=we.light_edge_mask(cur)
        if not m.any(): continue
        a=cur[...,3].astype(int); d=nd.distance_transform_edt(a>=8); ref=(a>=250)&(d>=3)
        _,(ry,rx)=nd.distance_transform_edt(~ref,return_indices=True)
        cur[m,:3]=np.minimum(cur[m,:3],cur[ry[m],rx[m],:3]); fx[i]=int(m.sum())
    log[c]=fx; print(c,'light-edge px recoloured',fx,flush=True)
    if fx: Image.fromarray(S).save(sp,compress_level=9)
json.dump(log,open('edge_log.json','w'))
