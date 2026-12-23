import sys, numpy as np; from PIL import Image
sys.path.insert(0,'/workspace/lillith/fluid3_work'); from interp import flow,_pm
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]
for c,segs in (('thirsty_bedroom_stare',[(166,192)]),('thirsty_fingertip_lip_drag',[(120,156),(166,192)])):
    S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')); n=S.shape[1]//400; fr=lambda i:_pm(S[:,(i%n)*400:(i%n)*400+400])
    for a,b in segs:
        out=[]
        for i in range(a,b):
            p0,p1=fr(i),fr(i+1); f=flow(p0,p1); m=(p0[...,3]>128); mag=np.hypot(f[...,0],f[...,1])[m]
            f2=flow(fr(i-1),p1); m2=np.hypot(f2[...,0],f2[...,1])[fr(i-1)[...,3]>128]
            out.append(f'{i%n}:{mag.mean():.2f}/{np.percentile(mag,95):.1f}|d2 {m2.mean():.2f}')
        print(c,a,b); print('  '.join(out))
