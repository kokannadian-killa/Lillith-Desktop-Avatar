import sys,json;sys.path.insert(0,'.');import fringeqa as F,numpy as np
from scipy import ndimage as nd
from b9_qa import bodymask
S8=np.ones((3,3)); out={}
for g in ('before','after'):
  for c in ['come_hither_crawl','kneel_sit_back_beckon','hip_sway_slow','perch_sit','blend_drag_held_to_perch_sit']:
    vis=[];dust=0;dustf=set()
    for i,pk in F.frames_mp4(f'b9/{g}/{c}/{c}.mp4',400,400):
      col,araw,a,P=F.unpack(pk,400); bm=bodymask(a)
      lab,n=nd.label(a>0,S8)
      if n<2: continue
      sz=nd.sum(np.ones(a.shape),lab,range(1,n+1)); big=int(np.argmax(sz))+1
      far=(a>0)&~nd.binary_dilation(bm,iterations=8)
      for k,sl in enumerate(nd.find_objects(lab)):
        if k+1==big: continue
        m=lab[sl]==k+1; am=int(a[sl][m].max())
        if am<16: dust+=1; dustf.add(i); continue
        vis.append(dict(f=i,px=int(sz[k]),y=[sl[0].start,sl[0].stop],x=[sl[1].start,sl[1].stop],amax=am,far=bool((far[sl]&m).any()),rgb=[int(v) for v in col[sl][m].mean(0)]))
    out[g+'/'+c]=dict(visible=vis,dust_islands=dust,dust_frames=len(dustf))
    print(g,c,'dust(a<16)',dust,'in',len(dustf),'frames; visible islands:',[(v['f'],v['px'],v['amax'],v['y'],v['x'],v['rgb'],'FAR' if v['far'] else '') for v in vis])
json.dump(out,open('b9_specks.json','w'))
