import sys, numpy as np; from PIL import Image, ImageDraw
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; out=sys.argv[2]; idx=[int(x) for x in sys.argv[3].split(',')]; clips=sys.argv[4:]
rows=[]
for c in clips:
    S=Image.open(f'{G}/{c}/{c}_sheet.png'); r=Image.new('RGB',(len(idx)*204,224),(20,20,24)); d=ImageDraw.Draw(r)
    for k,i in enumerate(idx):
        b=Image.new('RGBA',(400,400),(40,34,48,255)); b.alpha_composite(S.crop((i*400,0,i*400+400,400)).convert('RGBA')); r.paste(b.convert('RGB').resize((200,200)),(k*204,20)); d.text((k*204+2,4),f'{c[8:20]} f{i}',fill=(255,230,120))
    rows.append(r)
o=Image.new('RGB',(rows[0].width,224*len(rows))); [o.paste(r,(0,224*k)) for k,r in enumerate(rows)]; o.save(out)
