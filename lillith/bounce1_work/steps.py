import sys, json, numpy as np; from PIL import Image
sys.path.insert(0,'/workspace/lillith/fluid3_work'); from interp import flow,_pm
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; out={}
for c in sys.argv[3:]:
    S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')); n=S.shape[1]//400; P=[_pm(S[:,i*400:(i+1)*400]) for i in range(n)]
    st=[]
    for i in range(n):
        f=flow(P[i],P[(i+1)%n]); m=P[i][...,3]>128; st.append(float(np.hypot(f[...,0],f[...,1])[m].mean()))
    st=np.array(st); sm=np.convolve(np.r_[st[-2:],st,st[:2]],[.25,.5,.25],'same')[2:-2]
    jud=np.abs(st-sm)/np.maximum(sm,0.3)
    out[c]=st.tolist()
    print(c,'seam',round(st[-1],2),'neighbours',round(st[-2],2),round(st[0],2),'judder>0.2 frames',[(i,round(st[i],2)) for i in range(n) if jud[i]>0.2 and sm[i]>0.3],'mean judder',round(float(np.mean(jud[sm>0.3])),3),flush=True)
json.dump(out,open(sys.argv[2],'w'))
