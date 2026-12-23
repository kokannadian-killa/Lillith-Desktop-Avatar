#!/usr/bin/env python3
"""Low-disk two-pass ISCC: pass 1 hashes each slice as soon as it is complete
and deletes it; pass 2 verifies each slice against pass 1, uploads it to the
draft release and deletes it. Only ~2 slices sit on disk at a time; ISCC is
paused (SIGSTOP) while free disk < 8e9+0.2G and during each upload.
usage: stream.py [--resume2]"""
import hashlib, os, subprocess, sys, time, json, shutil
W = '/var/tmp/lillith-b75/win'; os.chdir(W)
SHA = os.environ.get('SHA7', '6c0a131'); FULL = os.environ.get('FULL', '6c0a13168eaa6ce11a7ce62d58860be87b960290')
R = 'kokannadian-killa/Lillith-Desktop-Avatar'; TAG = f'test-build-{SHA}-setup'
T = os.environ.get('TREE', '/workspace/lillith/wt-gate75'); FLOOR = 8_000_000_000
env = dict(os.environ)
env['PATH'] = f'{W}/tools/wine11/opt/wine-stable/bin:' + env['PATH']
env.update(WINEPREFIX=f'{W}/wpfx', WINEDEBUG='-all', WINEDLLOVERRIDES='winedbg.exe=d;mscoree,mshtml=')
def log(*a): print(time.strftime('%T'), *a, flush=True)
def free(): return shutil.disk_usage('/workspace').free
def memgb():
    for l in open('/proc/meminfo'):
        if l.startswith('MemAvailable'): return int(l.split()[1]) // 1048576
def sha(p):
    d = hashlib.sha256()
    with open(p, 'rb') as f:
        for b in iter(lambda: f.read(1 << 22), b''): d.update(b)
    return d.hexdigest()
def sh(c): return subprocess.run(c, shell=True, env=env)
def voicecheck():
    ok = os.path.isfile('stage/voice/python/pythonw.exe') and os.path.isfile('stage/voice/models/pocket/voices/lillith.npy')
    ok = ok and sh('cd stage/voice && sha256sum -c --quiet --ignore-missing SHA256SUMS').returncode == 0
    ok = ok and sh(f'env -u VOICE_ALLOW_STALE {T}/tools/lillith-voice/windows/check-payload-fresh.sh stage').returncode == 0
    if not ok: log('VOICE_CHECK_FAILED'); sys.exit(1)
HAVE = {}
def upload(path):
    name = os.path.basename(path); size = os.path.getsize(path)
    if HAVE.get(name) == size: log('already on release', name); return
    for t in range(6):
        if sh(f'gh release upload {TAG} -R {R} --clobber "{path}"').returncode == 0:
            q = subprocess.run(['gh', 'release', 'view', TAG, '-R', R, '--json', 'assets', '-q', f'.assets[]|select(.name=="{name}")|.size'], capture_output=True, text=True, env=env).stdout.strip()
            if q == str(size): log('uploaded', name, size); return
            log('size mismatch after upload', name, q, size)
        log('retry upload', name, t); time.sleep(10)
    log('UPLOAD_FAILED', name); sys.exit(5)
def iscc_pids():
    out = subprocess.run(['pgrep', '-f', r'ISCC\.exe|islzma|ISCmplr'], capture_output=True, text=True).stdout.split()
    return [int(x) for x in out if int(x) != os.getpid()]
def pause(on):
    for pid in iscc_pids():
        try: os.kill(pid, 19 if on else 18)
        except ProcessLookupError: pass
def wait_disk():
    if free() >= FLOOR + 200_000_000: return
    pause(True); log(f'PAUSED (free={free()} < floor+0.2G)')
    while free() < FLOOR + 400_000_000: time.sleep(10)
    pause(False); log(f'RESUMED free={free()}')
def run_pass(n, expect=None):
    for f in os.listdir('out'): os.remove(os.path.join('out', f))
    for _ in range(1080):
        if memgb() >= 4 and free() >= FLOOR + 400_000_000: break
        log(f'waiting mem={memgb()}G free={free()}'); time.sleep(20)
    else: log('NO_RESOURCES'); sys.exit(3)
    voicecheck(); log(f'pass {n} start free={free()} mem={memgb()}G')
    p = subprocess.Popen(['wine', r'C:\iscc\ISCC.exe', '/Q', f'/DSrcSha={SHA}', 'lillith.iss'], env=env)
    rows, k = [], 1
    while True:
        alive = p.poll() is None
        while True:
            cur = f'out/Lillith-Setup-{k}.bin'; nxt = f'out/Lillith-Setup-{k+1}.bin'
            if not os.path.exists(cur): break
            if alive and not os.path.exists(nxt): break
            h, s = sha(cur), os.path.getsize(cur); rows.append((os.path.basename(cur), h, s))
            if expect is not None:
                if k > len(expect) or expect[k-1][1] != h or expect[k-1][2] != s:
                    log('SLICE_DIFFERS_FROM_PASS1', cur); p.kill(); sys.exit(4)
                pause(True); upload(cur); pause(False)
            os.remove(cur); k += 1
        wait_disk()
        if not alive: break
        time.sleep(2)
    if p.returncode != 0: log('ISCC rc', p.returncode); sys.exit(7)
    log(f'pass {n} done: {len(rows)} slices, {sum(r[2] for r in rows)} bytes')
    return rows
def write_init(rows):
    with open('slices-init.iss', 'w') as f:
        f.write('procedure InitSlices();\nbegin\n  SetArrayLength(Slices, %d);\n' % len(rows))
        for i, (nm, h, sz) in enumerate(rows):
            f.write(f"  Slices[{i}].Name := '{nm}'; Slices[{i}].Hash := '{h}'; Slices[{i}].Size := {sz};\n")
        f.write('end;\n')
    json.dump(rows, open(f'slices-{SHA}.json', 'w'))
os.makedirs('out', exist_ok=True)
if not os.path.exists('slices-init.iss'):
    write_init([('Lillith-Setup-1.bin', '0' * 64, 1)])  # placeholder for pass 1
if os.path.exists(f'slices-{SHA}.json') and '--resume2' in sys.argv:
    rows1 = [tuple(r) for r in json.load(open(f'slices-{SHA}.json'))]
else:
    while True:  # fixpoint: slice 1 = DiskSliceSize - exe size, so the init row count must already match
        n0 = sum(1 for l in open('slices-init.iss') if '.Name :=' in l)
        rows1 = run_pass(1); write_init(rows1)
        if n0 == len(rows1): break
        log(f'init had {n0} rows, pass gave {len(rows1)}: repeating pass 1 with the sized init')
if sh(f'gh release view {TAG} -R {R} >/dev/null 2>&1').returncode != 0:
    if sh(f'gh release create {TAG} -R {R} --draft --prerelease --target {FULL} --title "Test build {SHA} — Windows one-file setup (resumable pieces)" -F release-notes-{SHA}.md').returncode != 0:
        log('DRAFT_CREATE_FAILED'); sys.exit(8)
q = subprocess.run(['gh', 'release', 'view', TAG, '-R', R, '--json', 'assets', '-q', '.assets[]|.name+" "+(.size|tostring)'], capture_output=True, text=True, env=env).stdout.split('\n')
HAVE.update({l.split()[0]: int(l.split()[1]) for l in q if l.strip()})
rows2 = run_pass(2, expect=rows1)
if len(rows2) != len(rows1): log('SLICE_COUNT_DIFFERS'); sys.exit(4)
log('SLICES_IDENTICAL_ACROSS_PASSES', len(rows2)); log('exe', os.path.getsize('out/Lillith-Setup.exe'), sha('out/Lillith-Setup.exe'))
log('STREAM_DONE')
