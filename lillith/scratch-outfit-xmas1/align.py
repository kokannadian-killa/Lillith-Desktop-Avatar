#!/usr/bin/env python3
"""align.py <take> <src> [--apply] [--no-dy]: integer shift of every frame of $LILLITH_V2/<take> so its frame 0 body
silhouette (tail/thin parts removed, hat zone excluded) best overlaps <src> frame 0 from the repo sheet."""
import sys,glob,os,json,numpy as np,cv2
from PIL import Image
take,src=sys.argv[1],sys.argv[2]; apply='--apply' in sys.argv; nody='--no-dy' in sys.argv
V2='/workspace/lillith/assets/generated_v2'; G='/workspace/lillith/wt-outfit-xmas1/assets/generated'
def f0(sheet): return np.asarray(Image.open(sheet).convert('RGBA'))[:, :400]
def mask(a):
  m=(a[...,3]>128).astype(np.uint8); m=cv2.morphologyEx(m,cv2.MORPH_OPEN,np.ones((7,7),np.uint8)); return m
S=mask(f0(f'{G}/{src}/{src}_sheet.png')); T=mask(f0(f'{V2}/{take}/{take}_sheet.png'))
ys=np.where(S.any(1))[0]; cut=int(ys.min()+0.25*(ys.max()-ys.min())); S[:cut]=0
best=(0,0,0)
for dy in ([0] if nody else range(-30,31)):
  for dx in range(-40,41):
    W=np.roll(np.roll(T,dy,0),dx,1).copy(); W[:cut]=0
    i=(W&S).sum(); u=(W|S).sum(); v=i/u
    if v>best[0]: best=(v,dx,dy)
v,dx,dy=best; print(f'{take} vs {src}: shift dx={dx} dy={dy} iou={v:.3f}')
if apply and (dx or dy):
  def sh(im):
    a=np.asarray(im.convert('RGBA')); o=np.zeros_like(a)
    H,Wd=a.shape[:2]
    ys0,ys1=max(0,dy),min(H,H+dy); xs0,xs1=max(0,dx),min(Wd,Wd+dx)
    o[ys0:ys1,xs0:xs1]=a[ys0-dy:ys1-dy,xs0-dx:xs1-dx]; o[393:]=0; return Image.fromarray(o,'RGBA')
  d=f'{V2}/{take}'
  for p in glob.glob(f'{d}/frames/*.png'): sh(Image.open(p)).save(p)
  shp=f'{d}/{take}_sheet.png'; s=Image.open(shp).convert('RGBA'); N=s.width//400
  out=Image.new('RGBA',s.size,(0,0,0,0))
  for k in range(N): out.paste(sh(s.crop((k*400,0,k*400+400,400))),(k*400,0))
  out.save(shp); json.dump(dict(dx=dx,dy=dy,iou=float(v)),open(f'/workspace/lillith/scratch-outfit-xmas1/align_{take}.json','w'))
  print('applied')
