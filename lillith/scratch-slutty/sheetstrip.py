import sys, numpy as np
from PIL import Image
d=sys.argv[1]; c=d.rstrip('/').split('/')[-1]; k=int(sys.argv[2]) if len(sys.argv)>2 else 8
im=Image.open(f'{d}/{c}_sheet.png').convert('RGBA'); N=im.width//400
idx=np.linspace(0,N-1,k).astype(int)
o=Image.new('RGBA',(400*k,400),(40,40,48,255))
for j,i in enumerate(idx): o.alpha_composite(im.crop((i*400,0,i*400+400,400)),(j*400,0))
o.convert('RGB').save(f'built_{c}.png'); print(N, list(idx))
