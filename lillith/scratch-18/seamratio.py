import sys,numpy as np;from PIL import Image
for p in sys.argv[1:]:
    s=np.asarray(Image.open(p).convert('RGBA')).astype(np.int16);F=s.shape[1]//400;A=[s[:,i*400:(i+1)*400] for i in range(F)]
    g=[np.abs(A[i+1]-A[i]).mean() for i in range(F-1)];print(p.split('/')[-1],round(float(np.abs(A[0]-A[-1]).mean()/(np.median(g)+1e-6)),2))
