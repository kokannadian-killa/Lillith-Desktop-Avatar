import json, numpy as np; from PIL import Image, ImageDraw
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-thirsty1/assets/generated'; SB=json.load(open('steps_nbefore.json')); SA=json.load(open('steps_nafter.json')); D=json.load(open('drop_scan_nbefore.json'))
pick={'oops_bikini_tie_catch':[118,121],'oops_strap_snap_lean':[61,51],'thirsty_pant_lip_bite_lean':[84,156]}
rows=[]
for c,fs in pick.items():
    O=Image.open(f'orig_{c}.png'); N=Image.open(f'{G}/{c}/{c}_sheet.png'); row=Image.new('RGB',(1600,300),(16,16,20)); d=ImageDraw.Draw(row)
    d.text((6,4),f'{c}: matte dropouts before | after (green bg)        speed per frame (flow px): red before, green after',fill=(255,230,120))
    x=6
    for i in fs:
        s,y0,y1,x0,x1=max(D[c]['comps'][str(i)]); cy,cx=(y0+y1)//2,(x0+x1)//2; Y,X=int(np.clip(cy-40,0,320)),int(np.clip(cx-40,0,320))
        for S,lab in ((O,'before'),(N,'after')):
            b=Image.new('RGBA',(400,400),(0,140,0,255)); b.alpha_composite(S.crop((i*400,0,i*400+400,400)).convert('RGBA'))
            row.paste(b.convert('RGB').crop((X,Y,X+80,Y+80)).resize((160,160),Image.NEAREST),(x,40)); d.text((x,204),f'f{i} {lab}',fill=(220,220,220)); x+=164
    gx,gw,gy,gh=x+20,1600-x-30,30,250; sb,sa=np.array(SB[c]),np.array(SA[c]); m=max(sb.max(),sa.max())
    for s,col in ((sb,(230,80,80)),(sa,(90,220,120))): d.line([(gx+gw*i/191,gy+gh-gh*np.sqrt(v/m)) for i,v in enumerate(s)],fill=col,width=2)
    d.text((gx,gy+gh+4),'sqrt scale; f0..f191, cut f96',fill=(160,160,160)); rows.append(row)
o=Image.new('RGB',(1600,300*len(rows))); [o.paste(r,(0,300*k)) for k,r in enumerate(rows)]; o.save('/workspace/lillith/chat_shots/thirsty1b_polish.png')
