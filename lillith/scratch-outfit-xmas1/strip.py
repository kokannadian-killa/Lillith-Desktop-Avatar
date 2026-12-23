import sys,subprocess,numpy as np
from PIL import Image
v,out=sys.argv[1],sys.argv[2]; n=int(sys.argv[3]) if len(sys.argv)>3 else 12
fc=int(subprocess.run(['ffprobe','-v','error','-count_frames','-select_streams','v','-show_entries','stream=nb_read_frames','-of','csv=p=0',v],capture_output=True,text=True).stdout.split()[0])
idx=[round(i*(fc-1)/(n-1)) for i in range(n)]
fr=[]
for i in idx:
  p=subprocess.run(['ffmpeg','-v','error','-i',v,'-vf',f'select=eq(n\\,{i})','-vframes','1','-f','image2pipe','-vcodec','png','-'],capture_output=True).stdout
  import io; fr.append(Image.open(io.BytesIO(p)).convert('RGB').resize((320,180)))
s=Image.new('RGB',(320*6,180*((n+5)//6)),'gray')
for k,f in enumerate(fr): s.paste(f,((k%6)*320,(k//6)*180))
s.save(out); print(fc,'frames')
