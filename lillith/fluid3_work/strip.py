import sys, json, numpy as np
from PIL import Image, ImageDraw
exec(open('/workspace/lillith/fluid3_work/scan.py').read().split('root = sys.argv')[0])
d, out, a, b = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]); sc = float(sys.argv[5]) if len(sys.argv)>5 else 0.5
j, fr = frames(d); idx = list(range(a, min(b, len(fr))))
s = int(400*sc); cols = min(8, len(idx)); rows = (len(idx)+cols-1)//cols
im = Image.new('RGB', (cols*s, rows*s), (40, 40, 48)); dr = ImageDraw.Draw(im)
for k, i in enumerate(idx):
    f = Image.fromarray(fr[i]).resize((s, s)); bg = Image.new('RGBA', (s, s), (40, 40, 48, 255)); bg.alpha_composite(f)
    im.paste(bg.convert('RGB'), ((k%cols)*s, (k//cols)*s)); dr.text(((k%cols)*s+4, (k//cols)*s+4), str(i), fill=(255,255,0))
im.save(out)
