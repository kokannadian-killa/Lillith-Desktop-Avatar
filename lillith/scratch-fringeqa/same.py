import json,sys,numpy as np
from PIL import Image
for n in sys.argv[1:]:
    j=json.load(open(f'{n}/{n}.json')); b=j['base_clip'].split('/')[-1]; bf=j['base_frames']
    E=np.asarray(Image.open(f'{n}/{n}_sheet.png').convert('RGBA')); B=np.asarray(Image.open(f'{b}/{b}_sheet.png').convert('RGBA'))
    fr=[]
    for i in range(0,len(bf),3):
        e=E[:400,i*400:(i+1)*400].astype(int); bo=B[:400,bf[i]*400:(bf[i]+1)*400].astype(int)
        body=bo[...,3]>0; same=np.abs(e-bo).max(-1)<=2
        fr.append(round((same&body).sum()/max(body.sum(),1),3))
    print(n,b,bf[:4],fr)
