"""rendsheet.py clip out.png [src=v2|wt]: all frames of rendered sheet on grey, 16 cols x 150px tiles, numbered"""
import sys,numpy as np
from PIL import Image,ImageDraw
c,out=sys.argv[1:3]; src=sys.argv[3] if len(sys.argv)>3 else 'v2'
p=f'/workspace/lillith/assets/generated_v2/{c}/{c}_sheet.png' if src=='v2' else f'/workspace/lillith/wt-thirsty1/assets/generated/{c}/{c}_sheet.png'
sh=Image.open(p).convert('RGBA'); n=sh.width//400; cols=16; T=150
S=Image.new('RGB',(cols*T,((n+cols-1)//cols)*T),(90,90,90))
for i in range(n):
    t=Image.new('RGBA',(400,400),(120,120,120,255)); t.alpha_composite(sh.crop((i*400,0,i*400+400,400)))
    t=t.convert('RGB').resize((T,T)); ImageDraw.Draw(t).text((2,2),str(i),fill=(255,255,0)); S.paste(t,((i%cols)*T,(i//cols)*T))
S.save(out); print(n)
