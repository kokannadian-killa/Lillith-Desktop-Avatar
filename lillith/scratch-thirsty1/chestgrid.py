import sys;from PIL import Image,ImageDraw
c,out,a,b=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4]); src=sys.argv[5] if len(sys.argv)>5 else 'v2'
p=f'/workspace/lillith/assets/generated_v2/{c}/{c}_sheet.png' if src=='v2' else f'/workspace/lillith/wt-thirsty1/assets/generated/{c}/{c}_sheet.png'
sh=Image.open(p).convert('RGBA'); fr=list(range(a,b)); cols=10; W,H=220,200
o=Image.new('RGB',(cols*W,((len(fr)+cols-1)//cols)*H),(0,0,0))
for j,i in enumerate(fr):
    t=Image.new('RGBA',(W,H),(0,140,0,255)); t.alpha_composite(sh.crop((i*400+90,70,i*400+90+W,70+H)))
    t=t.convert('RGB'); ImageDraw.Draw(t).text((2,2),str(i),fill=(255,255,0)); o.paste(t,((j%cols)*W,(j//cols)*H))
o.save(out)
