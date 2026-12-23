import sys,numpy as np;from PIL import Image
Image.MAX_IMAGE_PIXELS=None
c,x,y,w=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4]);fs=list(map(int,sys.argv[5].split(',')));out=sys.argv[6]
G='/workspace/lillith/wt-polish-thirsty1/assets/generated'
O=Image.open(f'orig_{c}.png');N=Image.open(f'{G}/{c}/{c}_sheet.png');s=max(1,240//w)
o=Image.new('RGB',(len(fs)*w*s,2*w*s))
for r,S in enumerate((O,N)):
  for k,i in enumerate(fs):
    b=Image.new('RGBA',(400,400),(255,0,200,255));b.alpha_composite(S.crop((i*400,0,i*400+400,400)).convert('RGBA'))
    o.paste(b.convert('RGB').crop((x,y,x+w,y+w)).resize((w*s,w*s),Image.NEAREST),(k*w*s,r*w*s))
o.save(out)
