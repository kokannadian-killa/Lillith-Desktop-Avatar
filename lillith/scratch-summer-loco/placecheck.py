#!/usr/bin/env python3
"""placecheck.py <take> <src>: frame count, fps, first/last-frame placement (bbox bottom, lower-body centroid x) vs source."""
import sys,json,numpy as np
from PIL import Image
t,s=sys.argv[1:3]; G='/workspace/lillith/wt-outfit-xmas1/assets/generated'
def load(n):
  j=json.load(open(f'{G}/{n}/{n}.json')); sh=np.asarray(Image.open(f'{G}/{n}/{n}_sheet.png').convert('RGBA'))
  N=sh.shape[1]//400; return j,[sh[:,k*400:(k+1)*400] for k in (0,N-1)],N
def pl(f):
  a=f[...,3]>128; ys,xs=np.where(a); t,b=ys.min(),ys.max(); band=a[int(t+0.4*(b-t)):b+1]
  return int(b), round(float(np.where(band)[1].mean()),1), int(t)
jt,ft,Nt=load(t); js,fs,Ns=load(s)
print(f'{t}: frames {Nt} vs {Ns} {"OK" if Nt==Ns else "MISMATCH"}, fps {jt.get("fps")} vs {js.get("fps")}, durations {"same" if jt.get("frame_durations_ms")==js.get("frame_durations_ms") else "DIFF"}')
for k,lab in ((0,'first'),(1,'last')):
  bt,xt,tt=pl(ft[k]); bs,xs,ts=pl(fs[k]); print(f'  {lab}: bottom {bt} vs {bs} (d{bt-bs}), lower-body x {xt} vs {xs} (d{xt-xs:.1f}), top {tt} vs {ts}')
