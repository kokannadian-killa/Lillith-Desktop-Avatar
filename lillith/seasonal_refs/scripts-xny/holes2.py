import sys,numpy as np; from PIL import Image; from scipy import ndimage as nd
c=sys.argv[1]; im=np.array(Image.open(f'assets/generated/{c}/{c}_sheet.png').convert('RGBA')); N=im.shape[1]//400
res={}; S8=np.ones((3,3),bool)
for k in range(N):
    cell=im[:,k*400:(k+1)*400]; a=cell[...,3]; t=a<128
    lab,n=nd.label(t)
    border=set(np.unique(np.concatenate([lab[0],lab[-1],lab[:,0],lab[:,-1]])))
    sz=nd.sum(t,lab,range(1,n+1))
    for i in range(1,n+1):
        if i in border or not (4<=sz[i-1]<=600): continue
        m=lab==i; ring=nd.binary_dilation(m,S8,iterations=3)&~m&(a>200)
        if ring.sum()==0: continue
        lum=cell[...,:3][ring].astype(int).mean(-1); dark=(lum<110).mean()
        ys,xs=np.nonzero(m)
        res.setdefault(k,[]).append((int(sz[i-1]),int(xs.mean()),int(ys.mean()),round(float(dark),2)))
fr=[k for k,v in res.items() if any(d>=0.5 for *_,d in v)]
print(c,'frames w/ small dark-ringed holes',len(fr),fr[:40])
for k in fr[:6]: print(k,[h for h in res[k] if h[3]>=0.5])
