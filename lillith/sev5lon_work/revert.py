import sys,numpy as np;from PIL import Image
G='/workspace/lillith/wt-polish-sev5lon/assets/generated';c=sys.argv[1];sp=f'{G}/{c}/{c}_sheet.png'
S=np.asarray(Image.open(sp).convert('RGBA')).copy();O=np.asarray(Image.open(f'/workspace/lillith/sev5lon_work/orig_{c}.png').convert('RGBA'))
for i in map(int,sys.argv[2:]): S[:,i*400:i*400+400]=O[:,i*400:i*400+400]; print('reverted',c,i)
Image.fromarray(S).save(sp,compress_level=9)
