import sys, numpy as np
sys.path.insert(0,'/workspace/lillith/scratch-fringeqa')
import fringeqa as F
from PIL import Image, ImageDraw
from scipy import ndimage as nd
B='/workspace/lillith/scratch-fringeqa/b9'
S8=np.ones((3,3))
def frames(path, want):
    d={}
    for i,pk in F.frames_mp4(path,400,400):
        if i in want: d[i]=F.unpack(pk,400)
    return d
def render(col,araw,a,P,box,H,mark=True,bg=(90,90,110)):
    im=(P+(np.array(bg)*(255-a[...,None])+127)//255).astype(np.uint8)
    y0,y1,x0,x1=box
    img=Image.fromarray(im[y0:y1,x0:x1]); s=H/(y1-y0)
    img=img.resize((max(1,int((x1-x0)*s)),H),Image.LANCZOS)
    if mark:
        bm=F.bodymask(a) if hasattr(F,'bodymask') else None
        lab,n=nd.label(a>0,S8)
        if n>1:
            sz=nd.sum(np.ones(a.shape),lab,range(1,n+1)); big=int(np.argmax(sz))+1
            dr=ImageDraw.Draw(img)
            for k,sl in enumerate(nd.find_objects(lab)):
                if k+1==big or sz[k]<5: continue
                yy0,yy1,xx0,xx1=sl[0].start-3,sl[0].stop+3,sl[1].start-3,sl[1].stop+3
                dr.rectangle([(xx0-x0)*s,(yy0-y0)*s,(xx1-x0)*s,(yy1-y0)*s],outline=(255,40,40),width=2)
    return img
def row(label, items, H):
    # items: list of (tag, img)
    w=sum(i.width+4 for _,i in items)+170; out=Image.new('RGB',(w,H+18),(30,30,36)); d=ImageDraw.Draw(out)
    d.text((4,H//2),label,fill=(255,255,255)); x=170
    for t,i in items: out.paste(i,(x,16)); d.text((x+2,2),t,fill=(255,230,120)); x+=i.width+4
    return out
def clip_rows(spec,H):
    # spec: (title, [(tag, grp, clip, [frames], box)])
    rows=[]
    for label,grp,clip,fs,box in spec:
        d=frames(f'{B}/{grp}/{clip}/{clip}.mp4',set(fs))
        rows.append(row(label,[(f'f{f}',render(*d[f],box,H)) for f in fs],H))
    return rows
def stack(rows,out):
    W=max(r.width for r in rows); Ht=sum(r.height+6 for r in rows)
    o=Image.new('RGB',(W,Ht),(20,20,24)); y=0
    for r in rows: o.paste(r,(0,y)); y+=r.height+6
    o.save(out); print(out,o.size)
if __name__=='__main__':
    import json; spec=json.loads(sys.argv[1]); H=int(sys.argv[2]); stack(clip_rows(spec,H),sys.argv[3])
