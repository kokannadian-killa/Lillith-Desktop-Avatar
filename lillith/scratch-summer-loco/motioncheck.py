#!/usr/bin/env python3
"""motioncheck.py <take> <src>: exit 1 if take centroid jump or loop seam > max(10, 1.5*source+3)."""
import sys,subprocess,re
t,s=sys.argv[1:3]; S='/workspace/lillith/scratch-outfit-xmas1/kit/popcheck.py'
def g(c):
  o=subprocess.run(['python3',S,c],capture_output=True,text=True).stdout
  j=float(re.search(r'all ([\d.]+)px',o).group(1)); m=re.search(r'loop seam ([\d.]+)px',o); return j,(float(m.group(1)) if m else 0.0)
jt,st=g(t); js,ss=g(s); lim=lambda v: max(10,1.5*v+3)
ok=jt<=lim(js) and st<=lim(ss); print(f'motion {t}: jump {jt} vs src {js}, seam {st} vs src {ss} -> {"OK" if ok else "HOLD"}'); sys.exit(0 if ok else 1)
