"""tags_drool.py clip=severity: tags + severity/system fields on manifest.json entry and per-clip json (matches thirsty_* siblings)."""
import json,sys
W='/workspace/lillith/wt-drool1/assets/generated'; man=f'{W}/manifest.json'
m=json.load(open(man)); by={a['name']:a for a in m['animations']}
for arg in sys.argv[1:]:
    n,s=arg.split('='); s=int(s)
    tags=[t for t in by[n].get('tags',[]) if not t.startswith('severity:')]
    tags=sorted(set(tags+['allure','baked_motion','cleavage_zoom','idle_variant','variant_of:idle','thirsty','drool',f'severity:{s}']))
    kv=dict(tags=tags,severity=s,system=False,allure=True)
    by[n].update(kv); jp=f'{W}/{n}/{n}.json'; j=json.load(open(jp)); j.update(kv)
    j['drool_strand']={'renderer':'code-composited (scratch-drool1/strand.py): verlet chain 18 nodes lip->cleavage, AA polyline 4x supersampled, clear alpha ~0.36 core + 0.58 highlight','frames_visible':'k6-165, grows k6-24, thins k138-152, breaks k152, gone k166','note':'video model generated no fluid; strand drawn in code after matte/holefill'}
    json.dump(j,open(jp,'w'),indent=2); print(n,tags)
open(man,'w').write(json.dumps(m,indent=1)+'\n')
