#!/usr/bin/env python3
"""Install the previous Windows setup under wine to harvest its third-party
payload, deleting each slice once setup has moved past it (low disk)."""
import os, re, subprocess, time, shutil, signal
W = '/var/tmp/lillith-b75/win'; os.chdir(W); PREV = f'{W}/prev'; FLOOR = 8_000_000_000
env = dict(os.environ); env['PATH'] = f'{W}/tools/wine11/opt/wine-stable/bin:' + env['PATH']
env.update(WINEPREFIX=f'{W}/wpfx', WINEDEBUG='-all', WINEDLLOVERRIDES='winedbg.exe=d;mscoree,mshtml=')
LOG = f'{W}/wpfx/drive_c/inst75.log'
def log(*a): print(time.strftime('%T'), *a, flush=True)
def free(): return shutil.disk_usage('/workspace').free
def open_slices():
    got = set()
    for pid in os.listdir('/proc'):
        if not pid.isdigit(): continue
        try:
            for fd in os.listdir(f'/proc/{pid}/fd'):
                try: t = os.readlink(f'/proc/{pid}/fd/{fd}')
                except OSError: continue
                m = re.match(re.escape(PREV) + r'/Lillith-Setup-(\d+)\.bin', t)
                if m: got.add(int(m.group(1)))
        except OSError: pass
    return got
def setup_pids():
    out = subprocess.run(['pgrep', '-f', r'Lillith-Setup'], capture_output=True, text=True).stdout.split()
    return [int(x) for x in out if int(x) != os.getpid()]
def pause(on):
    for p in setup_pids():
        try: os.kill(p, signal.SIGSTOP if on else signal.SIGCONT)
        except ProcessLookupError: pass
if os.path.exists(LOG): os.remove(LOG)
p = subprocess.Popen(['xvfb-run', '-a', 'wine', f'{PREV}/Lillith-Setup.exe', '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART',
                      '/COMPONENTS=main,voice', '/TASKS=', r'/DIR=C:\lil75', r'/LOG=C:\inst75.log'], env=env)
verified = False; maxopen = 0; paused = False
while p.poll() is None:
    if not verified and os.path.exists(LOG) and 'All data files verified' in open(LOG, errors='ignore').read():
        verified = True; log('setup verified all slices')
    if verified:
        o = open_slices()
        if o: maxopen = max(maxopen, max(o))
        for k in range(1, maxopen):
            f = f'{PREV}/Lillith-Setup-{k}.bin'
            if os.path.exists(f) and k not in o: os.remove(f); log('deleted slice', k)
    fr = free()
    if not paused and fr < FLOOR + 200_000_000: pause(True); paused = True; log('PAUSED free', fr)
    elif paused and fr > FLOOR + 600_000_000: pause(False); paused = False; log('RESUMED free', fr)
    time.sleep(1)
log('setup rc', p.returncode)
