import sys, numpy as np; from PIL import Image
sys.path.insert(0,'/workspace/lillith/fluid3_work'); from interp import flow,_pm
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]
for c in sys.argv[2:]:
    S=Image.open(f'{G}/{c}/{c}_sheet.png'); P={i:_pm(np.asarray(S.crop((i*400,0,i*400+400,400)).convert('RGBA'))) for i in range(90,103)}
    r=[]
    for i in range(90,102):
        f=flow(P[i],P[i+1]); m=np.hypot(f[...,0],f[...,1])[P[i][...,3]>128]; r.append(f'{i}:{m.mean():.2f}/p99 {np.percentile(m,99):.1f}/max {m.max():.1f}')
    print(c,'  '.join(r))
