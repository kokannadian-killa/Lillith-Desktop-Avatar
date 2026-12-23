import sys, json, numpy as np; from PIL import Image
sys.path.insert(0,'/workspace/lillith/wt-polish-thirsty1/tools/matte-clean'); import protect
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-thirsty1/assets/generated'; c=sys.argv[1]; R=json.load(open('retime_log.json'))
O=np.asarray(Image.open(f'orig_{c}.png').convert('RGBA')); sp=f'{G}/{c}/{c}_sheet.png'; S=np.asarray(Image.open(sp).convert('RGBA')).copy()
src={f:(j,t) for k,v in R.items() if k.startswith(c) for f,j,t in v['src']}
for f in map(int,sys.argv[2:]):
    j,t=src[f]; r=j if t<0.5 else j+1
    cur=S[:,f*400:(f+1)*400]; o=O[:,r*400:(r+1)*400]; b=protect.check(o,cur)
    new,k=protect.restore(o,cur); a=protect.check(o,new); S[:,f*400:(f+1)*400]=new
    print(f,'ref',r,'before',{x:b[x] for x in ('hole_px','eaten_px','lost')},'after',{x:a[x] for x in ('hole_px','eaten_px','lost')},'px',k)
Image.fromarray(S).save(sp,compress_level=9)
