#!/usr/bin/env python3
"""mirror_final.py SRC DST: DST frames/sheet = per-cell horizontal flip of SRC's final (matted) frames.
Keeps DST's json from build_clip --mirror-to (facing etc.); anchor 200 on a 400 canvas, so a flip keeps placement."""
import sys, os, glob, json
from PIL import Image, ImageOps
V2='/workspace/lillith/assets/generated_v2'; s,d=sys.argv[1:3]
fs=sorted(glob.glob(f'{V2}/{s}/frames/*.png')); os.makedirs(f'{V2}/{d}/frames',exist_ok=True)
for f in glob.glob(f'{V2}/{d}/frames/*.png'): os.remove(f)
cells=[]
for i,f in enumerate(fs):
    im=ImageOps.mirror(Image.open(f).convert('RGBA')); im.save(f'{V2}/{d}/frames/{d}_{i:02d}.png'); cells.append(im)
sh=Image.new('RGBA',(400*len(cells),400),(0,0,0,0))
for i,c in enumerate(cells): sh.paste(c,(400*i,0))
sh.save(f'{V2}/{d}/{d}_sheet.png')
j=json.load(open(f'{V2}/{d}/{d}.json')); assert j['frame_count']==len(cells),(j['frame_count'],len(cells))
print(d,len(cells),'frames mirrored from',s)
