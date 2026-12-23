import sys,numpy as np; from PIL import Image; from scipy import ndimage as nd
c=sys.argv[1]; im=np.array(Image.open(f'assets/generated/{c}/{c}_sheet.png').convert('RGBA')); N=im.shape[1]//400
res={}
for k in range(N):
    a=im[:,k*400:(k+1)*400,3]; t=a<128
    lab,n=nd.label(t); 
    if n<2: continue
    border=set(np.unique(np.concatenate([lab[0],lab[-1],lab[:,0],lab[:,-1]])))
    sz=nd.sum(t,lab,range(1,n+1))
    for i in range(1,n+1):
        if i in border or sz[i-1]<6: continue
        ys,xs=np.nonzero(lab==i)
        if 100<ys.mean()<300 and 120<xs.mean()<290: res.setdefault(k,[]).append((int(sz[i-1]),int(xs.mean()),int(ys.mean())))
big={k:v for k,v in res.items() if any(s>=6 for s,_,_ in v)}
print(c,'frames with interior holes (torso box):',len(big)); print({k:v for k,v in list(big.items())[:12]})
