import json,sys,numpy as np;from PIL import Image,ImageDraw
Image.MAX_IMAGE_PIXELS=None
D=json.load(open('drop_scan_nbefore.json'));out=[]
for c,fs in [('oops_strap_snap_lean',[51,53,61,2]),('oops_bikini_tie_catch',[118,121,161]),('thirsty_pant_lip_bite_lean',[84,156,48])]:
    S=Image.open(f'orig_{c}.png')
    for i in fs:
        px,y0,y1,x0,x1=max(D[c]['comps'][str(i)]);cy,cx=(y0+y1)//2,(x0+x1)//2;Y,X=int(np.clip(cy-50,0,300)),int(np.clip(cx-50,0,300))
        row=Image.new('RGB',(3*200,220),(0,0,0))
        for k,j in enumerate([i-1,i,i+1]):
            b=Image.new('RGBA',(400,400),(0,150,0,255));b.alpha_composite(S.crop((j*400,0,j*400+400,400)).convert('RGBA'))
            row.paste(b.convert('RGB').crop((X,Y,X+100,Y+100)).resize((200,200)),(k*200,0))
        ImageDraw.Draw(row).text((4,204),f'{c} f{i-1},{i},{i+1} px{px}',fill=(255,255,0));out.append(row)
o=Image.new('RGB',(1200,220*((len(out)+1)//2)))
for k,r in enumerate(out):o.paste(r,((k%2)*600,(k//2)*220))
o.save('dv.png')
