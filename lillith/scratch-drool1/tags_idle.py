"""tags_thirsty.py clip=severity ...: tags + severity fields on manifest.json entries and per-clip json."""
import json,sys
W='/workspace/lillith/wt-drool1/assets/generated'; man=f'{W}/manifest.json'
m=json.load(open(man)); by={a['name']:a for a in m['animations']}
for arg in sys.argv[1:]:
    n,s=arg.split('='); s=int(s); extra=['oops'] if n.startswith('oops_') else ['idle_variant','variant_of:idle']
    tags=[t for t in by[n].get('tags',[]) if not t.startswith('severity:')]
    tags=sorted(set(tags+['allure','baked_motion','cleavage_zoom','idle_tease',f'severity:{s}']+extra))
    kv=dict(tags=tags,severity=s,system=False,allure=True)
    by[n].update(kv); jp=f'{W}/{n}/{n}.json'; j=json.load(open(jp)); j.update(kv); json.dump(j,open(jp,'w'),indent=2)
    print(n,tags)
open(man,'w').write(json.dumps(m,indent=1)+'\n')
