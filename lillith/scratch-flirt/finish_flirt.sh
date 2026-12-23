#!/bin/bash
# finish_flirt.sh "<clips>": tags -> branch reset onto origin/main (no own commits yet) -> manifest rebuild -> cargo gates (cargo lock) -> commit -> push
set -u -o pipefail
S=/workspace/lillith/scratch-flirt; WT=/workspace/lillith/wt-flirt; CL="$1"; cd $WT
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-flirt CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 9 ] && { echo "disk ${free}G stop"; exit 3; }
flock /tmp/lillith-video.lock python3 $S/tags_flirt.py $CL || exit 4
python3 - "$CL" <<'PY' || exit 5
import json,sys
m=json.load(open('assets/generated/manifest.json')); keep=sys.argv[1].split()
e=[a for a in m['animations'] if a['name'] in keep]; assert len(e)==len(keep),(len(e),len(keep))
json.dump(e,open('/workspace/lillith/scratch-flirt/entries.json','w'),indent=2); print('saved',len(e))
PY
git checkout -- assets/generated/manifest.json assets/generated/manifest.toml
git fetch -q origin && git switch -q -C feat/seasonal-flirt-set origin/main && echo "base $(git rev-parse HEAD)"
python3 - <<'PY' || exit 6
import json,subprocess
s=subprocess.check_output(['git','show','HEAD:assets/generated/manifest.json'],text=True); m=json.loads(s)
ind=2 if s.startswith('{\n  "') else 1
e=json.load(open('/workspace/lillith/scratch-flirt/entries.json')); have={a['name'] for a in m['animations']}
assert not have & {a['name'] for a in e}, 'name clash'
m['animations']+=e; open('assets/generated/manifest.json','w').write(json.dumps(m,indent=ind)+'\n'); print('manifest',len(m['animations']),'indent',ind)
PY
G(){ echo "=== $* ($(date +%T))"; "$@"; echo "rc=$?"; }
exec 9>/tmp/lillith-cargo.lock; echo "waiting cargo lock $(date +%T)"; flock 9; echo "got cargo lock $(date +%T)"
G cargo run -q -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical
G cargo run -q -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
G cargo fmt --all --check
G cargo test -j 2 -p lillith-anim -p lillith-core -p import-manifest --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked|^error" 
flock -u 9
for c in $CL; do git add assets/generated/$c; done; git add assets/generated/manifest.json assets/generated/manifest.toml
git diff --cached --stat | tail -1
