import sys, numpy as np; from PIL import Image
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; tiles=[]
for c,fs in (('thirsty_bedroom_stare',[92,100,141]),('thirsty_fingertip_lip_drag',[45,47,52])):
    S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')).astype(np.int16); n=S.shape[1]//400
    for i in fs:
        A=[S[:,k*400:(k+1)*400] for k in (i-1,i,i+1)]
        m=(np.abs(A[1][...,3]-(A[0][...,3]+A[2][...,3])/2)>48)&(np.abs(A[0][...,3]-A[2][...,3])<16)
        ys,xs=np.nonzero(m); cy,cx=int(np.median(ys)),int(np.median(xs)); print(c,i,'n',int(m.sum()),'bbox',ys.min(),ys.max(),xs.min(),xs.max(),'center',cy,cx)
        y0,x0=np.clip(cy-50,0,300),np.clip(cx-50,0,300)
        for k,a in enumerate(A):
            b=Image.new('RGBA',(400,400),(40,34,48,255)); b.alpha_composite(Image.fromarray(a.astype(np.uint8))); t=np.asarray(b.convert('RGB')).copy()
            if k==1: t2=t.copy(); t2[m]=(0,255,0); tiles.append(t2[y0:y0+100,x0:x0+100])
            tiles.append(t[y0:y0+100,x0:x0+100])
rows=[np.concatenate(tiles[r*4:(r+1)*4],1) for r in range(len(tiles)//4)]
Image.fromarray(np.concatenate(rows,0)).resize((800,1200),Image.NEAREST).save('/workspace/lillith/thpolish_work/spk.png')
