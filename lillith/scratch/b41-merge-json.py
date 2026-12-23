import json,subprocess,sys
B='9e2446f42e857975787d662f682c71d97e17a637'
def load(r): return json.loads(subprocess.check_output(['git','show',f'{r}:assets/generated/manifest.json']))
b,o,t=load(B),load('HEAD'),load('8e3d787')
for k in b:
    if k!='animations':
        if b[k]!=t[k]: print('THEIRS changed top key',k)
        if b[k]!=o[k]: print('OURS changed top key',k)
ix=lambda m:{a['name']:a for a in m['animations']}
bi,oi,ti=ix(b),ix(o),ix(t)
print('counts base/ours/theirs',len(bi),len(oi),len(ti))
print('theirs removed',set(bi)-set(ti),'ours removed',set(bi)-set(oi))
tch=[n for n in bi if n in ti and bi[n]!=ti[n]]; print('theirs modified existing',tch)
new=[n for n in ti if n not in bi]; print('theirs new',new)
assert not (set(new)&set(oi))
out=dict(o); out['animations']=o['animations']+[ti[n] for n in new]
s=json.dumps(out,indent=1,ensure_ascii=False)+'\n'
orig=subprocess.check_output(['git','show','HEAD:assets/generated/manifest.json']).decode()
print('roundtrip-identical-format', json.dumps(o,indent=1,ensure_ascii=False)+'\n'==orig)
if '--write' in sys.argv: open('assets/generated/manifest.json','w').write(s); print('written',len(out['animations']))
for n in new: print(n, ti[n].get('severity'), ti[n].get('system'), [x for x in ti[n]['tags'] if x.startswith('sev')])
