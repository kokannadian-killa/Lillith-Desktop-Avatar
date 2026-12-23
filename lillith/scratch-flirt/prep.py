"""prep.py <newclip> <raw.mp4> [oldclip]: resample the 193-frame raw take to 121 frames (loop kept: first=last)
into /tmp/zoom_tease_cache/<newclip>_a so zoom_tease --stop 121 gives 60 frames @12 fps (= the source clip's count).
Reuses isnet masks from /tmp/zoom_tease_cache/<oldclip>_a when present."""
import sys,os,subprocess,glob,shutil
new,raw=sys.argv[1],sys.argv[2]; old=sys.argv[3] if len(sys.argv)>3 else None
d=f'/tmp/zoom_tease_cache/{new}_a'; os.makedirs(d,exist_ok=True)
t=f'/tmp/zoom_tease_cache/{new}_raw'; os.makedirs(t,exist_ok=True)
subprocess.run(['ffmpeg','-v','error','-nostdin','-y','-i',raw,f'{t}/f_%03d.png'],check=True)
n=len(glob.glob(f'{t}/f_*.png')); N=121; reuse=0
for j in range(N):
    i=1+round(j*(n-1)/(N-1))
    shutil.move(f'{t}/f_{i:03d}.png',f'{d}/f_{j+1:03d}.png') if os.path.exists(f'{t}/f_{i:03d}.png') else shutil.copy(f'{d}/f_{j:03d}.png',f'{d}/f_{j+1:03d}.png')
    if old and os.path.exists(f'/tmp/zoom_tease_cache/{old}_a/m_{i:03d}.png'):
        shutil.copy(f'/tmp/zoom_tease_cache/{old}_a/m_{i:03d}.png',f'{d}/m_{j+1:03d}.png'); reuse+=1
shutil.rmtree(t); print(new,'src frames',n,'->',N,'masks reused',reuse)
