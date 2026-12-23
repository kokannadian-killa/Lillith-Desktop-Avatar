#!/usr/bin/env python3
"""reg.py SRC_PAD NEW OUT [--below FRAC]: scale+translate NEW so its body silhouette (thin parts removed,
upper part with hat excluded) best overlaps SRC_PAD's. Writes OUT (1280x720 white bg) and prints s,tx,ty,iou."""
import sys,numpy as np,cv2
src,new,out=sys.argv[1:4]; below=float(sys.argv[4]) if len(sys.argv)>4 else 0.22
def mask(img):
  m=(img.min(2)<228).astype(np.uint8)
  m=cv2.morphologyEx(m,cv2.MORPH_OPEN,np.ones((11,11),np.uint8))
  return m
A=cv2.imread(src); B=cv2.imread(new); B=cv2.resize(B,(1280,720),interpolation=cv2.INTER_LANCZOS4)
ma=mask(A); ys=np.where(ma.any(1))[0]; t,b=ys.min(),ys.max(); cut=int(t+below*(b-t))
ma[:cut]=0
mb=mask(B)
best=None
def score(s,tx,ty):
  M=np.float32([[s,0,tx],[0,s,ty]]); w=cv2.warpAffine(mb,M,(1280,720),flags=cv2.INTER_NEAREST); w[:cut]=0
  i=(w&ma).sum(); u=(w|ma).sum(); return i/u
ysb=np.where(mb.any(1))[0]; xsb=np.where(mb.any(0))[0]
xa=np.where(ma.any(0))[0]
for s in np.arange(0.70,1.15,0.01):
  ty=b-s*ysb.max(); 
  tx=(np.where(ma[cut:].any(0))[0].mean())-s*np.where(mb[cut:].any(0))[0].mean() if False else xa.mean()-s*xsb.mean()
  sc=score(s,tx,ty)
  if best is None or sc>best[0]: best=(sc,s,tx,ty)
sc,s,tx,ty=best
for it in range(3):
  for ds in (-0.006,-0.003,0,0.003,0.006):
    for dx in range(-8,9,2):
      for dy in range(-8,9,2):
        v=score(s+ds,tx+dx,ty+dy)
        if v>sc: sc,best=v,(v,s+ds,tx+dx,ty+dy)
  sc,s,tx,ty=best
M=np.float32([[s,0,tx],[0,s,ty]])
o=cv2.warpAffine(B,M,(1280,720),flags=cv2.INTER_LANCZOS4,borderValue=(255,255,255))
cv2.imwrite(out,o); print(f's={s:.3f} tx={tx:.1f} ty={ty:.1f} iou={sc:.3f}')
