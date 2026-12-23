"""even out timing inside fixed-endpoint segments by resampling along flow arc length (frame count unchanged).
spec: clip:a:b:mode  (frames a and b kept; b may equal N = loop seam frame 0). mode smooth = [1,2,1]^2 smoothed speed, ease = Hermite ease-out to the seam."""
import sys, json, numpy as np; from PIL import Image
sys.path.insert(0,'/workspace/lillith/fluid3_work'); from interp import inbetween
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; ST=json.load(open(sys.argv[2])); specs=sys.argv[3:]; log={}
by={}
for s in specs: c,a,b,m=s.split(':'); by.setdefault(c,[]).append((int(a),int(b),m))
for c,segs in by.items():
    sp=f'{G}/{c}/{c}_sheet.png'; S=np.asarray(Image.open(sp).convert('RGBA')).copy(); n=S.shape[1]//400; orig=S.copy()
    fr=lambda i:orig[:,(i%n)*400:(i%n)*400+400]; st=np.array(ST[c])
    for a,b,m in segs:
        s=st[a:b].copy(); N=len(s); L=s.sum(); P=np.r_[0,np.cumsum(s)]
        if m=='smooth':
            v=s.copy()
            for _ in range(2): v=np.convolve(np.r_[st[a-1],v,st[b%n]],[.25,.5,.25],'valid')
            v=v/v.sum()*L
        else:  # ease: Hermite position curve, entry speed v0 (from the step before), exit speed v1 (the hold after the seam)
            v0,v1=float(st[a-1]),float(st[b%n]); u=np.arange(N+1)/N
            pos=(-2*u**3+3*u**2)*L+(u**3-2*u**2+u)*v0*N+(u**3-u**2)*v1*N; v=np.diff(pos)
        T=np.r_[0,np.cumsum(v)]; T[-1]=L; rec=[]
        for k in range(1,N):
            j=int(np.clip(np.searchsorted(P,T[k],'right')-1,0,N-1)); t=(T[k]-P[j])/max(P[j+1]-P[j],1e-6)
            if t<0.05: f=fr(a+j); tt=0
            elif t>0.95: f=fr(a+j+1); tt=1
            else: f=inbetween(fr(a+j),fr(a+j+1),float(t)); tt=round(float(t),2)
            S[:,((a+k)%n)*400:((a+k)%n)*400+400]=f; rec.append([a+k,a+j,tt])
        log[f'{c}:{a}:{b}:{m}']=dict(old_steps=[round(x,2) for x in s],new_steps=[round(float(x),2) for x in v],src=rec)
        print(c,a,b,m,'old',np.round(s,2).tolist(),'\n   new',np.round(v,2).tolist(),flush=True)
    Image.fromarray(S).save(sp,compress_level=9)
json.dump(log,open('/workspace/lillith/thpolish_work/retime_log.json','w'),indent=1)
