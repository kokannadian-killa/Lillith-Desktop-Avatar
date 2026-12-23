import sys, json, numpy as np
from PIL import Image
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; clips=sys.argv[2:]
def feat(f):
    a=f.astype(np.float32); al=a[...,3:4]/255
    return np.concatenate([a[...,:3]*al,a[...,3:4]],-1).reshape(200,2,200,2,4).mean((1,3))
out={}
for c in clips:
    S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')); n=S.shape[1]//400
    F=[feat(S[:,i*400:(i+1)*400]) for i in range(n)]
    st=[float(np.abs(F[(i+1)%n]-F[i]).mean()) for i in range(n)]   # st[n-1] = seam
    # flicker/pop: frame i that differs from both neighbours much more than the neighbours differ from each other
    pop=[]
    for i in range(n):
        p,q=F[(i-1)%n],F[(i+1)%n]; dn=float(np.abs(p-q).mean()); di=float((np.abs(F[i]-p).mean()+np.abs(F[i]-q).mean())/2)
        pop.append(round(di-dn/2,2))
    al=[float((S[:,i*400:(i+1)*400,3]>16).sum()) for i in range(n)]
    ach=[abs(al[(i+1)%n]-al[i])/max(al[i],1)*100 for i in range(n)]
    med=float(np.median(st)); 
    jerk=[st[i]/max(np.median([st[(i+k)%n] for k in (-3,-2,-1,1,2,3)]),1e-3) for i in range(n)]
    o=dict(n=n,seam=round(st[-1],2),med_step=round(med,2),max_step=round(max(st),2),argmax_step=int(np.argmax(st)),
      p95=round(float(np.percentile(st,95)),2),
      jerky=[(i,round(st[i],2),round(jerk[i],1)) for i in range(n) if jerk[i]>2.2 and st[i]>1.5*med],
      pops=[(i,pop[i]) for i in range(n) if pop[i]>max(1.0,1.2*med)],
      dup=[i for i in range(n) if st[i]<0.05*med],
      alpha_jumps=[(i,round(ach[i],1)) for i in range(n) if ach[i]>3])
    out[c]=o; print(c,json.dumps(o),flush=True)
    np.save(f'/workspace/lillith/winperch_work/{c}_steps_{sys.argv[0][-5:-3]}.npy',np.array(st))
json.dump(out,open('/workspace/lillith/winperch_work/an_out.json','w'))
