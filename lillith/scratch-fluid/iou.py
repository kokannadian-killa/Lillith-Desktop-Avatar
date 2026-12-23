import sys,numpy as np
from PIL import Image
def stats(p):
    a=np.array(Image.open(p))[...,3]>=128; N=a.shape[1]//400
    m=[a[:,i*400:(i+1)*400] for i in range(N)]
    ious=[]
    for i in range(N):
        x,y=m[i],m[(i+1)%N]; ious.append((x&y).sum()/max((x|y).sum(),1))
    ious=np.array(ious); k=np.clip((ious-0.5)/(0.95-0.5),0,1)
    return N,ious.mean(),ious.min(),(ious<0.5).sum(),k.mean()
for c in sys.argv[1:]:
    o=stats(f'/workspace/lillith/scratch-fluid/old/{c}/{c}_sheet.png'); n=stats(f'/workspace/lillith/wt-fluid-bounce/assets/generated/{c}/{c}_sheet.png')
    print(f'{c:30s} old N{o[0]} IoU mean {o[1]:.3f} min {o[2]:.3f} hard {o[3]} fadefrac {o[4]:.2f} | new N{n[0]} IoU mean {n[1]:.3f} min {n[2]:.3f} hard {n[3]} fadefrac {n[4]:.2f}')
