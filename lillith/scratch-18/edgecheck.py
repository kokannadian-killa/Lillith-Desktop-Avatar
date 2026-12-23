import sys, numpy as np
from PIL import Image
for d in sys.argv[1:]:
    c=d.rstrip('/').split('/')[-1]
    im=np.asarray(Image.open(f'{d}/{c}_sheet.png').convert('RGBA')).astype(int)
    a=im[...,3]; part=(a>0)&(a<255)
    br=im[...,:3].mean(-1)
    nearwhite=part&(im[...,:3].min(-1)>200)
    N=im.shape[1]//400
    perframe=[nearwhite[:,i*400:(i+1)*400].sum() for i in range(N)]
    print(f'{c}: frames {N} partial-alpha px {part.sum()} mean brightness {br[part].mean():.1f} near-white(min>200) {nearwhite.sum()} max/frame {max(perframe)}')
