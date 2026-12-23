import sys, numpy as np; from PIL import Image, ImageDraw
Image.MAX_IMAGE_PIXELS=None
G,c,fs,y0,x0,sz,out=sys.argv[1],sys.argv[2],[int(x) for x in sys.argv[3].split(',')],int(sys.argv[4]),int(sys.argv[5]),int(sys.argv[6]),sys.argv[7]
S=Image.open(f'{G}/{c}/{c}_sheet.png'); T=[]
for i in fs:
    b=Image.new('RGBA',(400,400),(0,140,0,255)); b.alpha_composite(S.crop((i*400,0,i*400+400,400)).convert('RGBA'))
    t=b.convert('RGB').crop((x0,y0,x0+sz,y0+sz)).resize((240,240),Image.NEAREST); ImageDraw.Draw(t).text((3,3),f'f{i}',fill=(255,255,0)); T.append(t)
cols=8; o=Image.new('RGB',(cols*242,((len(T)+cols-1)//cols)*242))
for k,t in enumerate(T): o.paste(t,((k%cols)*242,(k//cols)*242))
o.save(out)
