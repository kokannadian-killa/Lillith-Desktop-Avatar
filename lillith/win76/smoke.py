#!/usr/bin/env python3
"""Smoke: run the built setup under wine with slices downloaded from the draft,
until 'All data files verified' and lillith.exe matches the build; then kill."""
import os, subprocess, time, shutil, signal, json, hashlib, filecmp
W='/var/tmp/lillith-b75/win'; os.chdir(W); S=f'{W}/smoke'; FLOOR=8_000_000_000
env=dict(os.environ); env['PATH']=f'{W}/tools/wine11/opt/wine-stable/bin:'+env['PATH']
env.update(WINEPREFIX=f'{W}/wpfx', WINEDEBUG='-all', WINEDLLOVERRIDES='winedbg.exe=d;mscoree,mshtml=')
LOG=f'{W}/wpfx/drive_c/smoke76.log'; EXE=f'{W}/wpfx/drive_c/smoke76/lillith.exe'; REF='/workspace/lillith/b76-winbin/lillith.exe'
def log(*a): print(time.strftime('%T'),*a,flush=True)
def free(): return shutil.disk_usage('/workspace').free
SHA=os.environ['SHA7']; rows=json.load(open(f'slices-{SHA}.json'))
for nm,h,sz in rows:
    p=f'{S}/{nm}'
    if os.path.exists(p) and os.path.getsize(p)==sz: continue
    while free()<FLOOR+sz+300_000_000: log('wait disk',free()); time.sleep(30)
    for t in range(5):
        if subprocess.run(['gh','release','download',f'test-build-{SHA}-setup','-R','kokannadian-killa/Lillith-Desktop-Avatar','-p',nm,'-D',S,'--clobber']).returncode==0: break
        time.sleep(10)
    d=hashlib.sha256(open(p,'rb').read()).hexdigest()
    if d!=h or os.path.getsize(p)!=sz: log('REMOTE_SLICE_BAD',nm); raise SystemExit(2)
log('all',len(rows),'remote slices match pass hashes')
for f in (LOG,): 
    if os.path.exists(f): os.remove(f)
p=subprocess.Popen(['xvfb-run','-a','wine',f'{S}/Lillith-Setup.exe','/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',
    '/COMPONENTS=main','/TASKS=',r'/DIR=C:\smoke76',r'/LOG=C:\smoke76.log'],env=env)
verified=False; ok=False; paused=False; t0=time.time()
def spids(): return [int(x) for x in subprocess.run(['pgrep','-f','Lillith-Setup'],capture_output=True,text=True).stdout.split() if int(x)!=os.getpid()]
while p.poll() is None and time.time()-t0<5400:
    txt=open(LOG,errors='ignore').read() if os.path.exists(LOG) else ''
    if not verified and 'All data files verified' in txt: verified=True; log('SMOKE All data files verified')
    if os.path.exists(EXE) and os.path.getsize(EXE)==os.path.getsize(REF):
        time.sleep(3)
        if filecmp.cmp(EXE,REF,shallow=False): ok=True; log('SMOKE lillith.exe identical to build'); break
    fr=free()
    if not paused and fr<FLOOR+200_000_000:
        [os.kill(x,signal.SIGSTOP) for x in spids()]; paused=True; log('PAUSED',fr)
    elif paused and fr>FLOOR+600_000_000:
        [os.kill(x,signal.SIGCONT) for x in spids()]; paused=False; log('RESUMED',fr)
    time.sleep(2)
for x in spids():
    try: os.kill(x,signal.SIGCONT); os.kill(x,signal.SIGKILL)
    except ProcessLookupError: pass
subprocess.run(['wineserver','-k'],env=env)
log('SMOKE_RESULT verified=%s exe_identical=%s'%(verified,ok))
shutil.copy(LOG, f'{W}/smoke76.log') if os.path.exists(LOG) else None
