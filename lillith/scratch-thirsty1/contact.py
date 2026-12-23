import json
from PIL import Image, ImageDraw
W='/workspace/lillith/wt-thirsty1/assets/generated'
CL=[('thirsty_bedroom_stare',3),('thirsty_fingertip_lip_drag',3),('thirsty_heart_lollipop',3),('thirsty_pant_lip_bite_lean',3),('oops_bikini_tie_catch',4),('oops_strap_snap_lean',4)]
out=Image.new('RGBA',(3*400,2*(800+40)),(48,48,52,255)); d=ImageDraw.Draw(out)
for i,(c,s) in enumerate(CL):
    x=(i%3)*400; y=(i//3)*840; m=json.load(open(f'{W}/{c}/{c}.json'))
    z=m['cleavage_zoom']['zoom_per_frame']; f=max(range(len(z)),key=lambda k:z[k])
    sh=Image.open(f'{W}/{c}/{c}_sheet.png').convert('RGBA')
    for r,k in enumerate([0,f]): out.alpha_composite(sh.crop((k*400,0,k*400+400,400)),(x,y+r*400))
    d.text((x+6,y+806),f'{c}  severity {m.get("severity")} (exp {s})',fill='white')
    d.text((x+6,y+822),f'f0 / f{f} z{z[f]:.2f}  {len(z)}f  system={m.get("system")} allure={m.get("allure")}',fill='white')
p='/workspace/lillith/chat_shots/contact_thirsty1.png'; out.convert('RGB').save(p); print(p)
