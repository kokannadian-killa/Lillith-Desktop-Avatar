import sys;from PIL import Image
c,out=sys.argv[1:3]; fr=[int(x) for x in sys.argv[3].split(',')]; src=sys.argv[4] if len(sys.argv)>4 else 'v2'
p=f'/workspace/lillith/assets/generated_v2/{c}/{c}_sheet.png' if src=='v2' else f'/workspace/lillith/wt-thirsty1/assets/generated/{c}/{c}_sheet.png'
sh=Image.open(p).convert('RGBA'); o=Image.new('RGBA',(400*len(fr),400),(0,150,0,255))
for j,i in enumerate(fr): o.alpha_composite(sh.crop((i*400,0,i*400+400,400)),(j*400,0))
o.convert('RGB').save(out)
