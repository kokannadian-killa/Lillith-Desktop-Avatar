"""drool_apply.py clip [--dry]: composite the code-drawn strand onto the cleaned sheet (backup predrool_sheet.png), repack mp4,
export close-ups to review/."""
import sys,json,subprocess,os,numpy as np,cv2
from PIL import Image
sys.path.insert(0,'/workspace/lillith/scratch-drool1'); import strand
WT='/workspace/lillith/wt-drool1'; S='/workspace/lillith/scratch-drool1'; c=sys.argv[1]; dry='--dry' in sys.argv
d=f'{WT}/assets/generated/{c}'; p=f'{d}/{c}_sheet.png'; bk=f'{S}/predrool_sheet.png'
if not os.path.exists(bk): Image.open(p).save(bk)
im=np.array(Image.open(bk).convert('RGBA')); N=im.shape[1]//400
XF=json.load(open(f'{S}/xform_{c}.json')); assert len(XF)==N, (len(XF),N)
P=strand.simulate(); assert len(P)==N
lip,clv=strand.endpoints(); info=[]
for k in range(N):
    cell=im[:,k*400:(k+1)*400]; s=XF[k]['s']; o=np.array(XF[k]['o'])
    new=strand.render(cell,P[k],s,o); im[:,k*400:(k+1)*400]=new
    if P[k]:
        L=lip[k]*s+o; Cc=clv[k]*s+o; info.append((k,round(s,3),L.round(1).tolist(),Cc.round(1).tolist()))
os.makedirs(f'{S}/review',exist_ok=True)
json.dump(info,open(f'{S}/review/strand_canvas_pts.json','w'))
print('strand frames',len(info),'first',info[0],'last',info[-1])
assert (im[393:,:,3]==0).all(), 'rows>=393 touched'
if not dry:
    Image.fromarray(im).save(p)
    js=json.load(open(f'{d}/{c}.json')); v=js.get('video'); crf=v.get('crf',16) if isinstance(v,dict) else 16
    subprocess.run([sys.executable,f'{WT}/tools/video-pipeline/pack_mp4.py',d,'--force','--crf',str(crf),'--manifest',f'{WT}/assets/generated/manifest.json'],check=True,capture_output=True); print('repacked crf',crf)
else:
    Image.fromarray(im).save(f'{S}/review/drool_dry_sheet.png'); print('dry sheet saved')
