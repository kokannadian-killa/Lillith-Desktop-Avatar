import sys,numpy as np; from PIL import Image
c=sys.argv[1]; st=int(sys.argv[2]) if len(sys.argv)>2 else 8; out=sys.argv[3] if len(sys.argv)>3 else f'/workspace/lillith/scratch-xny/review/out_{c}.png'
sh=Image.open(f'/workspace/lillith/wt-xny/assets/generated/{c}/{c}_sheet.png').convert('RGBA'); N=sh.size[0]//400
fr=list(range(0,N,st)); cols=8; rows=(len(fr)+cols-1)//cols; T=200
W=Image.new('RGBA',(cols*T,rows*T),(45,45,45,255))
for j,k in enumerate(fr):
    t=sh.crop((k*400,0,k*400+400,400)).resize((T,T),Image.LANCZOS); W.alpha_composite(t,((j%cols)*T,(j//cols)*T))
W.convert('RGB').save(out); print(out,len(fr))
