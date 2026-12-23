import sys; from PIL import Image
src,dst=sys.argv[1:3]; im=Image.open(src).convert('RGB'); w,h=im.size
H=int(h*1.08); W=int(H*16/9); c=Image.new('RGB',(W,H),(255,255,255)); c.paste(im,((W-w)//2,H-h-int(h*0.02)))
c.resize((1280,720),Image.LANCZOS).save(dst); print(im.size,'->',dst)
