import sys, json, numpy as np; from PIL import Image
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; res={}
for c in sys.argv[3:]:
    S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')).astype(np.int16); n=S.shape[1]//400
    A=[S[:,i*400:(i+1)*400,3] for i in range(n)]; L=[(S[:,i*400:(i+1)*400,:3].astype(np.int32).sum(-1)*S[:,i*400:(i+1)*400,3]//765) for i in range(n)]
    fa=[];fl=[]
    for i in range(n):
        p,q,x=A[i-1],A[(i+1)%n],A[i]; fa.append(int(((np.abs(x-(p+q)/2)>48)&(np.abs(p-q)<16)).sum()))
        p,q,x=L[i-1],L[(i+1)%n],L[i]; fl.append(int(((np.abs(x-(p+q)/2)>40)&(np.abs(p-q)<12)).sum()))
    res[c]=dict(alpha_flicker=fa,luma_flicker=fl)
    print(c,'alpha flick total',sum(fa),'max',max(fa),'@',int(np.argmax(fa)),'top',sorted(range(n),key=lambda i:-fa[i])[:8],'| luma flick total',sum(fl),'max',max(fl),'@',int(np.argmax(fl)),'top',sorted(range(n),key=lambda i:-fl[i])[:8])
json.dump(res,open(sys.argv[2],'w'))
