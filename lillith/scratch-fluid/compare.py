import numpy as np, json
from PIL import Image, ImageDraw, ImageFont
S='/workspace/lillith/scratch-fluid'; G='/workspace/lillith/wt-fluid-bounce/assets/generated'
clips=['idle_flirt_foot_tap','sway_dance','tail_wag','wave','idle_flirt_hands_behind_sway']
try: F=ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf',15); FB=ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf',17)
except: F=FB=ImageFont.load_default()
CW,CH=110,200; X0,X1=90,310
def cells(p,n):
    s=Image.open(p).convert('RGBA'); N=s.width//400
    out=[]
    for i in range(n):
        c=s.crop((i*400+X0,0,i*400+X1,400)).resize((CW,CH),Image.LANCZOS)
        bg=Image.new('RGBA',c.size,(40,40,46,255)); bg.alpha_composite(c); out.append(bg)
    return out,N
rows=[]
for c in clips:
    oj=json.load(open(f'{S}/old/{c}/{c}.json')); nj=json.load(open(f'{G}/{c}/{c}.json'))
    no=min(int(round(oj['fps'])),oj['frame_count']); nn=min(12,nj['frame_count'])
    o,_=cells(f'{S}/old/{c}/{c}_sheet.png',no); n,_=cells(f'{G}/{c}/{c}_sheet.png',nn)
    import os
    so=os.path.getsize(f'{S}/old/{c}/{c}_sheet.png')+os.path.getsize(f'{S}/old/{c}/{c}.mp4')
    sn=os.path.getsize(f'{G}/{c}/{c}_sheet.png')+os.path.getsize(f'{G}/{c}/{c}.mp4')
    rows.append((c,oj,nj,o,n,so,sn))
LW=230; W=LW+12*CW+20; H=50+len(rows)*(2*CH+60)
img=Image.new('RGB',(W,H),(24,24,28)); d=ImageDraw.Draw(img)
d.text((10,12),'Fluid pilot: first 1 s of each loop, old (top) vs 12 fps rebuild (bottom), same source span',font=FB,fill=(240,240,240))
y=50
for c,oj,nj,o,n,so,sn in rows:
    d.text((10,y),c,font=FB,fill=(255,200,240))
    for k,(lab,j,cs,sz) in enumerate((('old',oj,o,so),('new',nj,n,sn))):
        yy=y+26+k*(CH+8)
        d.text((10,yy+60),f"{lab}: {j['fps']:g} fps, {j['frame_count']} f",font=F,fill=(220,220,220))
        d.text((10,yy+80),f"loop {j['frame_count']/j['fps']:.2f} s",font=F,fill=(180,180,180))
        d.text((10,yy+100),f"sheet+mp4 {sz/1e6:.2f} MB",font=F,fill=(180,180,180))
        for i,ce in enumerate(cs): img.paste(ce.convert('RGB'),(LW+i*CW,yy))
    y+=2*CH+60
img.save('/workspace/lillith/chat_shots/fluid_pilot_compare.png',optimize=True); print(img.size)
