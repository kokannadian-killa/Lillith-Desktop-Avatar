"""After edits, restore strand pixels from orig (diff vs predrool) so polish never eats/recolours the drool."""
import sys, numpy as np
from PIL import Image
G='/workspace/lillith/wt-polish-drool1/assets/generated'
c='thirsty_pant_drool_lean'
sp=f'{G}/{c}/{c}_sheet.png'
CUR=np.asarray(Image.open(sp).convert('RGBA')).copy()
ORIG=np.asarray(Image.open(f'/workspace/lillith/drool1_work/orig_{c}.png').convert('RGBA'))
PRE=np.asarray(Image.open('/workspace/lillith/scratch-drool1/predrool_sheet.png').convert('RGBA'))
n=CUR.shape[1]//400; restored=0
for i in range(n):
    o=ORIG[:,i*400:(i+1)*400]; p=PRE[:,i*400:(i+1)*400]; d=np.abs(o.astype(int)-p.astype(int)).max(-1)>10
    if not d.any(): continue
    cur=CUR[:,i*400:(i+1)*400]
    # restore any strand px that changed
    ch=d & ~np.all(cur==o, axis=-1)
    if ch.any():
        cur[ch]=o[ch]; restored+=int(ch.sum())
Image.fromarray(CUR).save(sp, compress_level=9)
print('strand px restored', restored)
