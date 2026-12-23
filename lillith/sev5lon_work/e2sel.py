import sys,numpy as np;from PIL import Image
sys.path.insert(0,'/workspace/lillith/wt-polish-sev5lon/tools/video-pipeline');import white_edge as we
G='/workspace/lillith/wt-polish-sev5lon/assets/generated';c=sys.argv[1]
S=np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA'));O=np.asarray(Image.open(f'/workspace/lillith/sev5lon_work/orig_{c}.png').convert('RGBA'))
r=[i for i in range(192) if not np.array_equal(S[:,i*400:i*400+400],O[:,i*400:i*400+400]) and we.light_edge_mask(S[:,i*400:i*400+400]).sum()>we.light_edge_mask(O[:,i*400:i*400+400]).sum()]
print(' '.join(map(str,r)))
