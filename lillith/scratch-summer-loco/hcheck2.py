import sys,subprocess,numpy as np
p=subprocess.run(['ffmpeg','-v','error','-i',sys.argv[1],'-vf','scale=320:180','-f','rawvideo','-pix_fmt','rgb24','-'],capture_output=True).stdout
F=np.frombuffer(p,np.uint8).reshape(-1,180,320,3); hs=[];bs=[]
for f in F:
  m=f.min(2)<225; ys=np.where(m.any(1))[0]; hs.append(ys.max()-ys.min()); bs.append(ys.max())
print('h',min(hs),max(hs),'bottom',min(bs),max(bs))
