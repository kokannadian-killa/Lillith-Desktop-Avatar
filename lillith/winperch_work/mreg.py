"""index-mapped protect.check: retimed frames are compared to the nearest original they were resampled from."""
import sys, json, numpy as np; from PIL import Image
sys.path.insert(0,'/workspace/lillith/wt-polish-winperch/tools/matte-clean'); import protect
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; R=json.load(open('/workspace/lillith/winperch_work/retime_log.json')); out={}
for c in sys.argv[3:]:
    o=f'orig_{c}.png'
    O=np.asarray(Image.open('/workspace/lillith/winperch_work/'+o).convert('RGBA')); N=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')); n=O.shape[1]//400
    ref={i:[i] for i in range(n)}
    for k,v in R.items():
        if k.startswith(c+':'):
            for f,j,t in v['src']: ref[f%n]=[j%n] if t==0 else [(j+1)%n] if t==1 else [j%n,(j+1)%n]
    tot={'comp_drop':0,'lost':0,'lost_px':0,'hole_px':0,'eaten_px':0}; bad=[]
    for i in range(n):
        c_=N[:,i*400:(i+1)*400]
        sts=[protect.check(O[:,r*400:(r+1)*400],c_) for r in ref[i]]
        st=min(sts,key=lambda s:(protect.bad(s),s['lost']+s['comp_drop'],s['hole_px']+s['eaten_px']))
        for k in tot: tot[k]+=st[k]
        if protect.bad(st): bad.append((i,ref[i],{k:st[k] for k in tot if st[k]}))
    out[c]=dict(tot=tot,bad=bad); print(c,tot,'bad',len(bad),bad[:12],flush=True)
json.dump(out,open(sys.argv[2],'w'))
