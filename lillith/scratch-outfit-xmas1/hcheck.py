import sys,subprocess,numpy as np
v=sys.argv[1]
p=subprocess.run(['ffmpeg','-v','error','-i',v,'-vf','scale=640:360','-f','rawvideo','-pix_fmt','rgb24','-'],capture_output=True).stdout
F=np.frombuffer(p,np.uint8).reshape(-1,360,640,3)
out=[]
for i,f in enumerate(F):
  m=f.min(2)<225; ys,xs=np.where(m); out.append((i+1,ys.min()*2,ys.max()*2,xs.min()*2,xs.max()*2))
step=int(sys.argv[2]) if len(sys.argv)>2 else 8
for r in out[::step]: print(*r)
