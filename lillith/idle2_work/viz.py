import sys, json, numpy as np; from PIL import Image, ImageDraw
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; R=json.load(open(sys.argv[2])); sel=json.loads(sys.argv[3]); out=sys.argv[4]; rows=[]
for c,fs in sel.items():
    S=Image.open(f'{G}/{c}/{c}_sheet.png')
    for i in fs:
        s,y0,y1,x0,x1=max(R[c]['comps'][str(i)])
        cy,cx=(y0+y1)//2,(x0+x1)//2; Y,X=int(np.clip(cy-30,0,340)),int(np.clip(cx-30,0,340)); row=Image.new('RGB',(3*182,200),(0,0,0))
        for k,j in enumerate((i-1,i,i+1)):
            b=Image.new('RGBA',(400,400),(0,140,0,255)); b.alpha_composite(S.crop((j*400,0,j*400+400,400)).convert('RGBA'))
            t=b.convert('RGB').crop((X,Y,X+60,Y+60)).resize((180,180),Image.NEAREST); row.paste(t,(k*182,20))
        ImageDraw.Draw(row).text((2,2),f'{c[8:18]} f{i-1},{i},{i+1} comp {s}px',fill=(255,255,0)); rows.append(row)
o=Image.new('RGB',(2*546,((len(rows)+1)//2)*200))
for k,r in enumerate(rows): o.paste(r,((k%2)*546,(k//2)*200))
o.save(out)
