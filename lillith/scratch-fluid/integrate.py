import json,sys,shutil,os,numpy as np
from PIL import Image
WT='/workspace/lillith/wt-fluid-bounce'; G=f'{WT}/assets/generated'; S='/workspace/lillith/scratch-fluid'
DROP={'matte_clean','matte_clean_prev','matte_protect','fringe_polish2','video','matte_ab_of'}
for c in sys.argv[1:]:
    d=f'{G}/{c}'; ob=f'{S}/old/{c}'
    if not os.path.exists(ob): shutil.copytree(d,ob)
    o=json.load(open(f'{ob}/{c}.json')); n=json.load(open(f'{S}/v2/_matte_v2/{c}/{c}.json'))
    sheet=np.array(Image.open(f'{S}/v2/_matte_v2/{c}/{c}_sheet.png').convert('RGBA'))
    W=n.get('frame_width',400); N=n['frame_count']; assert sheet.shape[1]==W*N,(sheet.shape,N)
    dx=round(np.array(o['bbox_per_frame'])[:,0].mean()-np.array(n['bbox_per_frame'])[:,0].mean())
    if abs(dx)<3: dx=0
    dx=int(os.environ.get("DX_"+c,dx))
    if dx:
        out=np.zeros_like(sheet)
        for i in range(N):
            cell=sheet[:,i*W:(i+1)*W]; sh=np.zeros_like(cell)
            if dx<0: sh[:,:W+dx]=cell[:,-dx:]
            else: sh[:,dx:]=cell[:,:W-dx]
            out[:,i*W:(i+1)*W]=sh
        sheet=out
        n['bbox_per_frame']=[[b[0]+dx,b[1]+dx,b[2],b[3]] for b in n['bbox_per_frame']]
    snapped=0
    for i,b in enumerate(n['bbox_per_frame']):
        dy=392-b[3]
        if 1<=dy<=8:
            cell=sheet[:,i*W:(i+1)*W].copy(); sh=np.zeros_like(cell); sh[dy:]=cell[:-dy]
            sheet[:,i*W:(i+1)*W]=sh; n['bbox_per_frame'][i]=[b[0],b[1],b[2]+dy,b[3]+dy]; snapped+=1
    if snapped: print(c,'ground-snapped',snapped,'frames')
    Image.fromarray(sheet).save(f'{d}/{c}_sheet.png',optimize=True)
    j={k:v for k,v in o.items() if k not in DROP}
    for k,v in n.items():
        if k in DROP or k in ('notes','source_files'): continue
        j[k]=v
    j['notes']=o.get('notes','')+' | 12 fps fluid pilot (art/fluid-bounce): rebuilt from the same source span at 12 fps, even-time resample, same loop length'+(f', shifted {dx:+d} px to keep the idle-start alignment' if dx else '')
    j['fluid_pilot']={'old_fps':o['fps'],'old_frame_count':o['frame_count'],'x_shift_px':dx,'ground_snapped_frames':snapped}
    json.dump(j,open(f'{d}/{c}.json','w'),indent=2,ensure_ascii=False); open(f'{d}/{c}.json','a').write('\n')
    # manifest entry
    mp=f'{G}/manifest.json'; m=json.load(open(mp))
    e=[x for x in m['animations'] if x['name']==c][0]; e['fps']=12.0; e['frame_count']=N
    s=json.dumps(m,indent=1,ensure_ascii=False)+'\n'; open(mp,'w').write(s)
    print(c,'N',o['frame_count'],'->',N,'fps',o['fps'],'-> 12 dx',dx)
