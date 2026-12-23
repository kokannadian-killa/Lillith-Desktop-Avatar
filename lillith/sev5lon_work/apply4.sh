set -e
W=/workspace/lillith/sev5lon_work
C="lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention"
cd /workspace/lillith/wt-polish-sev5lon
echo "=== polish_sev5d ==="
python3 $W/polish_sev5d.py > $W/polish_sev5d.txt
echo "=== drop --apply ==="
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply4.txt
echo "=== post-drop drool+tint+pocket ==="
python3 - <<'PY'
import sys, numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/matte-clean'); import protect
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/video-pipeline'); import white_edge as we
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-sev5lon/assets/generated'; W='/workspace/lillith/sev5lon_work'

def drool_mask(cell):
    rgb=cell[...,:3].astype(np.float32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=210)&(sat<=40)&(a>60)
    band=np.zeros_like(pale); band[55:250,175:235]=True
    m=pale&band
    lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
    for L in range(1,k+1):
        mm=lab==L; s=int(mm.sum()); ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        if 25<=s<=1200 and h>=25 and w<=18 and ys.min()<=140 and ys.max()>=160:
            keep|=mm
    if keep.any(): keep=nd.binary_dilation(keep, iterations=1)&pale&band
    return keep

def fix(cell, orig):
    dm=drool_mask(orig)
    out=cell.copy(); nrest=ntint=nclear=ndesp=0
    if dm.any():
        ch=dm & ((out[...,3]<orig[...,3]-5) | (np.abs(out.astype(int)-orig.astype(int)).max(-1)>25))
        if ch.any(): out[ch]=orig[ch]; nrest=int(ch.sum())
    dm2=drool_mask(out)|dm
    rgb=out[...,:3].astype(np.int32); a=out[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pure=dm2&(mn>=236)&(sat<=12)&(a>=128)
    if pure.any():
        for ch in range(3): out[...,ch][pure]=np.minimum(out[...,ch][pure], 233)
        ntint=int(pure.sum())
    pk=we.pocket_mask(out)
    if dm2 is not None: pk=pk & ~dm2
    if pk.any():
        back=protect._backdrop(orig)
        cm=pk&back; dm_=pk&~back
        if cm.any(): out[cm]=0; nclear=int(cm.sum())
        if dm_.any():
            a=out[...,3]; rgb=out[...,:3].astype(np.int32)
            mn=rgb.min(-1); sat=rgb.max(-1)-mn
            pale=(mn>=220)&(sat<=20); solid=(a>=200)&~pale
            if solid.any():
                _, (ry,rx)=nd.distance_transform_edt(~solid, return_indices=True)
                out[...,:3][dm_]=out[...,:3][ry[dm_], rx[dm_]]
            else:
                for ch in range(3): out[...,ch][dm_]=np.minimum(out[...,ch][dm_], 230)
            ndesp=int(dm_.sum())
    return out, nrest, ntint, nclear, ndesp

for c in ['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']:
  sp=f'{G}/{c}/{c}_sheet.png'
  orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
  S=np.asarray(Image.open(sp).convert('RGBA')).copy(); n=S.shape[1]//400
  tr=tt=tc=td=0
  for i in range(n):
    o=orig[:,i*400:(i+1)*400]
    cur,r,t,cl,d=fix(S[:,i*400:(i+1)*400], o)
    S[:,i*400:(i+1)*400]=cur; tr+=r; tt+=t; tc+=cl; td+=d
  Image.fromarray(S).save(sp, compress_level=9)
  pk=sum(int(we.pocket_mask(S[:,i*400:(i+1)*400]).sum()) for i in range(n))
  print(c,'drool',tr,'tint',tt,'clear',tc,'despill',td,'we_pocket',pk)
PY
echo "=== mfix + edge2 ==="
cd $W
python3 mfix.py $C > mfix4_log.txt || true
for c in $C; do
  fr=$(python3 e2sel.py $c || true)
  echo "$c edge2: $fr" >> mfix4_log.txt
  [ -n "$fr" ] && python3 edge2.py $c $fr >> mfix4_log.txt || true
done
echo "=== final drool+tint+pocket after mfix ==="
python3 - <<'PY'
import sys, numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/matte-clean'); import protect
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/video-pipeline'); import white_edge as we
Image.MAX_IMAGE_PIXELS=None
G='/workspace/lillith/wt-polish-sev5lon/assets/generated'; W='/workspace/lillith/sev5lon_work'

def drool_mask(cell):
    rgb=cell[...,:3].astype(np.float32); a=cell[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pale=(mn>=210)&(sat<=40)&(a>60)
    band=np.zeros_like(pale); band[55:250,175:235]=True
    m=pale&band
    lab,k=nd.label(m,np.ones((3,3),bool)); keep=np.zeros_like(m)
    for L in range(1,k+1):
        mm=lab==L; s=int(mm.sum()); ys,xs=np.nonzero(mm)
        h=ys.max()-ys.min()+1; w=xs.max()-xs.min()+1
        if 25<=s<=1200 and h>=25 and w<=18 and ys.min()<=140 and ys.max()>=160:
            keep|=mm
    if keep.any(): keep=nd.binary_dilation(keep, iterations=1)&pale&band
    return keep

def fix(cell, orig):
    dm=drool_mask(orig)
    out=cell.copy(); nrest=ntint=nclear=ndesp=0
    if dm.any():
        ch=dm & ((out[...,3]<orig[...,3]-5) | (np.abs(out.astype(int)-orig.astype(int)).max(-1)>25))
        if ch.any(): out[ch]=orig[ch]; nrest=int(ch.sum())
    dm2=drool_mask(out)|dm
    rgb=out[...,:3].astype(np.int32); a=out[...,3]
    mn=rgb.min(-1); sat=rgb.max(-1)-mn
    pure=dm2&(mn>=236)&(sat<=12)&(a>=128)
    if pure.any():
        for ch in range(3): out[...,ch][pure]=np.minimum(out[...,ch][pure], 233)
        ntint=int(pure.sum())
    pk=we.pocket_mask(out)
    pk=pk & ~dm2
    if pk.any():
        back=protect._backdrop(orig)
        cm=pk&back; dm_=pk&~back
        if cm.any(): out[cm]=0; nclear=int(cm.sum())
        if dm_.any():
            a=out[...,3]; rgb=out[...,:3].astype(np.int32)
            mn=rgb.min(-1); sat=rgb.max(-1)-mn
            pale=(mn>=220)&(sat<=20); solid=(a>=200)&~pale
            if solid.any():
                _, (ry,rx)=nd.distance_transform_edt(~solid, return_indices=True)
                out[...,:3][dm_]=out[...,:3][ry[dm_], rx[dm_]]
            else:
                for ch in range(3): out[...,ch][dm_]=np.minimum(out[...,ch][dm_], 230)
            ndesp=int(dm_.sum())
    return out, nrest, ntint, nclear, ndesp

for c in ['lonely_perch_kick_feet_tease','lonely_perch_leg_cross_tease','lonely_perch_over_shoulder','lonely_sit_edge_lean_attention']:
  sp=f'{G}/{c}/{c}_sheet.png'
  orig=np.asarray(Image.open(f'{W}/orig_{c}.png').convert('RGBA'))
  S=np.asarray(Image.open(sp).convert('RGBA')).copy(); n=S.shape[1]//400
  tr=tt=tc=td=0
  for i in range(n):
    cur,r,t,cl,d=fix(S[:,i*400:(i+1)*400], orig[:,i*400:(i+1)*400])
    S[:,i*400:(i+1)*400]=cur; tr+=r; tt+=t; tc+=cl; td+=d
  Image.fromarray(S).save(sp, compress_level=9)
  pk=sum(int(we.pocket_mask(S[:,i*400:(i+1)*400]).sum()) for i in range(n))
  print(c,'final drool',tr,'tint',tt,'clear',tc,'despill',td,'we_pocket',pk)
PY
echo "=== pack_mp4 ==="
cd /workspace/lillith/wt-polish-sev5lon
for c in $C; do
  python3 tools/video-pipeline/pack_mp4.py assets/generated/$c --force --manifest assets/generated/manifest.json
done > $W/pack4.txt 2>&1
git checkout -- assets/generated/manifest.json
echo DONE > $W/apply4.done
echo APPLY4_DONE
