"""rev.py <clip> [frames...]: frames from the committed sheet on grey -> review/rev_<clip>.png"""
import sys
from PIL import Image
c=sys.argv[1]; W='/workspace/lillith/wt-flirt/assets/generated'
sh=Image.open(f'{W}/{c}/{c}_sheet.png').convert('RGBA'); n=sh.width//400
ks=[int(x) for x in sys.argv[2:]] or [round(i*(n-1)/9) for i in range(10)]
out=Image.new('RGB',(400*5,400*((len(ks)+4)//5)),(128,128,128))
for j,k in enumerate(ks):
    f=sh.crop((400*k,0,400*k+400,400)); bg=Image.new('RGBA',(400,400),(128,128,128,255)); bg.alpha_composite(f)
    out.paste(bg.convert('RGB'),((j%5)*400,(j//5)*400))
out.resize((out.width*5//8,out.height*5//8)).save(f'review/rev_{c}.png'); print(c,n,ks)
