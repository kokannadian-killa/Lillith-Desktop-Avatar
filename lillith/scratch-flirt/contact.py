import sys,os
from PIL import Image, ImageDraw
W='/workspace/lillith/wt-flirt/assets/generated'; out=sys.argv[1]
cl=[l.split()[0] for l in open('/workspace/lillith/scratch-flirt/jobs2.txt') if l.strip()]
cl=[c for c in cl if os.path.exists(f'{W}/{c}/{c}_sheet.png')]
T=260; im=Image.new('RGB',(T*3,(T+18)*((len(cl)+2)//3)),(60,40,70)); d=ImageDraw.Draw(im)
for k,c in enumerate(cl):
    sh=Image.open(f'{W}/{c}/{c}_sheet.png').convert('RGBA'); n=sh.width//400
    f=int(sys.argv[2]) if len(sys.argv)>2 else (31 if 'lip_bite' in c else 22)
    fr=sh.crop((400*f,0,400*f+400,400)); bg=Image.new('RGBA',(400,400),(128,128,128,255)); bg.alpha_composite(fr)
    x,y=(k%3)*T,(k//3)*(T+18); im.paste(bg.convert('RGB').resize((T,T)),(x,y+18)); d.text((x+3,y+3),f'{c} f{f}/{n}',fill='white')
im.save(out); print(out,len(cl))
