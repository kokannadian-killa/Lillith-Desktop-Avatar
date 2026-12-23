import json, sys, numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd
sys.argv=['x','9e2446f']; exec(open('qa3.py').read().split('base = sys.argv[1]')[0])
G='/workspace/lillith/wt-fluid3/assets/generated'
d=json.load(open('qa3.json')); tiles=[]
for c,r in d.items():
    N=cells(np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')))
    qs=sorted({x[1] for x in r['inserted_issues']+r['new_blobs'] if x[0]!='orig'} | {x[1] for x in r['new_blobs'] if x[0]=='orig'})
    for q in qs[:6]:
        trip=[]
        for z in (q-1,q,q+1):
            if not 0<=z<len(N): continue
            f=N[z]; bg=Image.new('RGBA',(400,400),(40,40,40,255)); bg.alpha_composite(Image.fromarray(f))
            a=f[...,3].astype(int); rgb=f[...,:3].astype(int); mn=rgb.min(-1); sat=rgb.max(-1)-mn
            W=(a>=200)&(mn>=225)&(sat<=20); near=nd.binary_dilation(a<128,S8,iterations=3)
            lab,n=nd.label(W,S8); dr=ImageDraw.Draw(bg)
            for s in nd.find_objects(lab):
                m=lab[s]>0
                if m.sum()>=6 and not near[s][m].any(): dr.rectangle([s[1].start-3,s[0].start-3,s[1].stop+3,s[0].stop+3],outline=(255,0,0,255))
            dr.text((5,5),f'{c} {z}',fill=(255,255,0,255)); trip.append(bg.convert('RGB').resize((260,260)))
        row=Image.new('RGB',(780,260)); [row.paste(t,(i*260,0)) for i,t in enumerate(trip)]; tiles.append(row)
out=Image.new('RGB',(1560,260*((len(tiles)+1)//2)))
for i,t in enumerate(tiles): out.paste(t,((i%2)*780,(i//2)*260))
out.save('flagged.png'); print(len(tiles), out.size)
