"""tags_flirt.py <id>__<clip>...: outfit-take tags (docs/OUTFIT_COVERAGE.md) + severity in manifest.json + per-clip json. NO cleavage_zoom."""
import json,sys
W='/workspace/lillith/wt-flirt/assets/generated'; man=f'{W}/manifest.json'
m=json.load(open(man)); by={a['name']:a for a in m['animations']}
SEV={'seduce_blow_kiss_screen':1,'seduce_lip_bite_glance':2,'hip_sway_slow':1}
KIND={'seduce_blow_kiss_screen':'flirt_idle','seduce_lip_bite_glance':'face_zoom','hip_sway_slow':'hip_sway'}
for n in sys.argv[1:]:
    sid,base=n.split('__'); assert base in by, base
    kv=dict(season=sid,outfit=sid,allure=True,severity=SEV[base],outfit_of=base)
    old=[t for t in by[n].get('tags',[]) if t!='cleavage_zoom']
    tags=sorted(set(old+['allure','baked_motion','seasonal',f'season:{sid}',f'outfit:{sid}',f'outfit_of:{base}','flirt_set',KIND[base]]))
    by[n].update(kv,tags=tags); jp=f'{W}/{n}/{n}.json'; j=json.load(open(jp)); j.update(kv,tags=tags); json.dump(j,open(jp,'w'),indent=2)
    print(n,SEV[base],tags, by[n]['frame_count'], by[base]['frame_count'])
open(man,'w').write(json.dumps(m,indent=2)+'\n')
