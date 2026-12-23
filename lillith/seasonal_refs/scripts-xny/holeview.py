import sys,numpy as np; from PIL import Image; from scipy import ndimage as nd
c=sys.argv[1]; frs=[int(x) for x in sys.argv[2].split(',')]; mx=int(sys.argv[3]) if len(sys.argv)>3 else 400
im=np.array(Image.open(f'assets/generated/{c}/{c}_sheet.png').convert('RGBA')); tiles=[]
for k in frs:
    cell=im[:,k*400:(k+1)*400].copy(); a=cell[...,3]; solid=a>=200; hole=nd.binary_fill_holes(solid)&~solid
    lab,n=nd.label(hole,np.ones((3,3),bool)); sz=nd.sum(hole,lab,range(1,n+1))
    hm=np.isin(lab,[i+1 for i,s in enumerate(sz) if s<=mx])
    bg=np.zeros_like(cell); bg[...,1]=160; bg[...,3]=255
    out=(cell[...,:3]*(a[...,None]/255)+bg[...,:3]*(1-a[...,None]/255)).astype(np.uint8); out[hm]=[255,0,255]
    tiles.append(Image.fromarray(out[60:300,80:320]).resize((360,360)))
W=Image.new('RGB',(360*len(tiles),360))
for i,t in enumerate(tiles): W.paste(t,(i*360,0))
W.save(f'/workspace/lillith/scratch-xny/hv_{c}.png')
