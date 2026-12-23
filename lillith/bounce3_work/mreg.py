"""frame-matched protect.check vs saved orig sheets (no retime)."""
import sys, json, numpy as np
from PIL import Image
sys.path.insert(0,"/workspace/lillith/wt-polish-bounce3/tools/matte-clean"); import protect
Image.MAX_IMAGE_PIXELS=None
G=sys.argv[1]; outp=sys.argv[2]; clips=sys.argv[3:]; W="/workspace/lillith/bounce3_work"; out={}
for c in clips:
    O=np.asarray(Image.open(f"{W}/orig_{c}.png").convert("RGBA"))
    N=np.asarray(Image.open(f"{G}/{c}/{c}_sheet.png").convert("RGBA"))
    n=O.shape[1]//400
    tot={"comp_drop":0,"lost":0,"lost_px":0,"hole_px":0,"eaten_px":0}; bad=[]
    for i in range(n):
        st=protect.check(O[:,i*400:(i+1)*400], N[:,i*400:(i+1)*400])
        for k in tot: tot[k]+=st[k]
        if protect.bad(st): bad.append((i,{k:st[k] for k in tot if st[k]}))
    out[c]=dict(tot=tot,bad=bad,frames=n); print(c,tot,"bad",len(bad),bad[:8],flush=True)
json.dump(out,open(outp,"w"))
