import sys,numpy as np
from PIL import Image
def bb(p):
  a=np.asarray(Image.open(p).convert('RGB').resize((1280,720))).astype(int); m=a.min(2)<230
  ys,xs=np.where(m); 
  # feet bottom, leg row widths at a few heights
  return ys.min(),ys.max(),xs.min(),xs.max(), m
for p in sys.argv[1:]:
  t,b,l,r,m=bb(p); 
  # horizontal center of mass in lower half
  ys,xs=np.where(m[(t+b)//2:]); print(p, Image.open(p).size, 'top',t,'bot',b,'l',l,'r',r,'lowcx',round(xs.mean(),1),'hgt',b-t)
