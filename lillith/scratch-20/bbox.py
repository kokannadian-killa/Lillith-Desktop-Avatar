import sys,subprocess,numpy as np
f=sys.argv[1]; W,H=1280,720
raw=subprocess.run(["ffmpeg","-v","error","-i",f,"-vf","select=not(mod(n\\,10))","-vsync","0","-f","rawvideo","-pix_fmt","gray","-"],capture_output=True).stdout
fr=np.frombuffer(raw,np.uint8).reshape(-1,H,W)
for i,g in enumerate(fr):
    m=g<200; ys=np.nonzero(m.any(1))[0]; xs=np.nonzero(m.any(0))[0]
    print(i*10, ys.min(), ys.max(), ys.max()-ys.min(), xs.min(), xs.max(), end=' | ')
print()
