#!/usr/bin/env python3
"""outfit_locomotion.py: reusable template for an outfit's 14 locomotion takes (<id>__<clip>, docs/OUTFIT_COVERAGE.md).

The 7 right-facing base loops are redrawn in outfit <id> from a Grok Imagine I2V take each; every *_left is a
cell-wise horizontal mirror of its *_right (the same convention as xmas__* and main's base loops).

Steps (run in order; each is idempotent and resumable, state in <scratch>/state.json):
  prompts  --outfit ID --desc "..."   write <scratch>/prompts.json: per-clip still-edit + video prompts, refs,
                                      first/last frame, duration (feed these to GenerateImage / GenerateVideo).
  pad      --outfit ID                pad/<still>_pad.png: frame 1 of each source take shrunk by K about the feet.
  build    --outfit ID --clip C       pick frames (leg-phase + loop closure vs the base clip's sheet), then
                                      new_pose ingest..finalize under flock /tmp/lillith-video.lock with the base
                                      clip's fps / scale/K / centering / baseline snap; copy+register+pack;
                                      matte_clean; tags (meta).  Raw take: <scratch>/raw/<id>__<C>_a.mp4.
  mirror   --outfit ID --clip C       <id>__C_left from <id>__C_right (x' = 399 - x), register+pack, meta.
  qa       --outfit ID [--clip C]     qa_all --white-edge --mp4 + fringeqa (+ placecheck) per clip.
  sheet    --outfit ID --out PNG      contact sheet: 3 frames per clip (first, middle, last) on grey.
  all      --outfit ID                build + mirror + qa every clip whose raw take exists, then sheet.

Env: LILLITH_ASSETS (v2/src video root), OUTFIT_WT (repo worktree, default: this repo), OUTFIT_SCRATCH,
FRINGEQA (fringeqa.py path, default /workspace/lillith/scratch-fringeqa/fringeqa.py).
Canvas 400x400, anchor (200,392), frame count/fps/timing/root_motion/contact_frames copied from the base clip.
Content: the outfit stays fully on and opaque; static full-body camera; no close-ups.
"""
import argparse, glob, json, os, subprocess, sys
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
WT = os.environ.get('OUTFIT_WT', os.path.normpath(os.path.join(HERE, '..', '..')))
G = os.path.join(WT, 'assets', 'generated')
FRINGEQA = os.environ.get('FRINGEQA', '/workspace/lillith/scratch-fringeqa/fringeqa.py')
LOCK = '/tmp/lillith-video.lock'
K = 0.85
# clip -> (source still the take starts from, move wording, seconds)
CLIPS = {
    'walk_right': ('walk_right', 'She walks forward with a relaxed confident stride, arms swinging naturally, twin-tails and tail bobbing gently.', 4),
    'walk_sassy_right': ('walk_right', 'She walks forward with a sassy hip-swaying stride, a confident smirk, one hand flicking at her side.', 4),
    'walk_saunter_right': ('walk_right', 'She saunters forward slowly and smoothly, an unhurried relaxed walk with a playful smile.', 4),
    'walk_skip_right': ('walk_right', 'She skips forward cheerfully, light hopping skip steps, arms swinging, a happy smile.', 4),
    'stalk_prowl_right': ('walk_right', 'She prowls forward with slow deliberate stalking steps, slightly crouched, a sly grin, tail swishing.', 4),
    'run_right': ('run_right', 'She runs forward fast with a full running stride, arms pumping, hair streaming.', 3),
    'strut_right': ('strut_right', 'She struts forward like on a runway, crossing one foot in front of the other, chin up, confident.', 3),
}
STILL_POSE = {'walk_right': 'mid-stride walking, facing right', 'run_right': 'mid-stride running, facing right',
              'strut_right': 'strutting mid-step, facing right'}
REFS = {'summer': 'summer.png', 'spring': 'spring.png', 'newyear': 'newyear.png', 'valentines': 'valentines.png',
        'halloween': 'halloween_outfit_ref.jpg', 'xmas': 'xmas_outfit_ref.jpg'}
VIDEO_BASE = ('Static locked-off side-view camera on a tripod: the camera never moves, never zooms, never pushes in; '
              'she stays the same small size in frame with white space around her, full body from horn tips to soles '
              'visible in every frame, plain pure white background, no floor, no shadow, no visual effects.')
VIDEO_TAIL = ('She stays in the same spot like on a treadmill, facing right. Her outfit stays fully in place and opaque. '
              'Ends back exactly in the starting pose.')


def sh(cmd, **kw):
    print('+', cmd if isinstance(cmd, str) else ' '.join(cmd), flush=True)
    return subprocess.run(cmd, shell=isinstance(cmd, str), cwd=WT, **kw)


def scratch(a):
    d = a.scratch or os.environ.get('OUTFIT_SCRATCH') or f'/workspace/lillith/scratch-{a.outfit}-loco'
    for s in ('pad', 'still', 'raw'):
        os.makedirs(os.path.join(d, s), exist_ok=True)
    return d


def src_json(c):
    return json.load(open(f'{G}/{c}/{c}.json'))


def cmd_prompts(a):
    d = scratch(a)
    ref = f'/workspace/lillith/seasonal_refs/{REFS.get(a.outfit, a.outfit + ".png")}'
    out = {'outfit': a.outfit, 'ref': ref, 'stills': {}, 'videos': {}}
    for st, pose in STILL_POSE.items():
        out['stills'][st] = {
            'refs': [f'{d}/pad/{st}_pad.png', ref], 'aspect_ratio': '16:9', 'save_as': f'{d}/still/{st}_edit.jpg',
            'description': ("Edit of image 1. Keep EVERYTHING in image 1 exactly the same: the adult woman's face, purple eyes, "
                            'blonde twin-tail hair with purple ribbons, blue-purple glowing horns, cyan tribal tattoos, exactly ONE '
                            f'black spade-tipped tail, the {pose} pose, her position, her size in the frame, the side-view camera, and '
                            'the plain pure white background with white margin around her and below her feet. Change ONLY her clothing '
                            f'to EXACTLY {a.desc}. The outfit stays fully in place and opaque. Zoomed-out full body, horn tips to soles '
                            'fully in frame, no shadow, no floor, no text.'),
            'then': f'python3 {d}/reg.py {d}/pad/{st}_pad.png {d}/still/{st}_edit.jpg {d}/still/{st}.png'}
    for c, (st, mv, dur) in CLIPS.items():
        out['videos'][c] = {'image_path': f'{d}/still/{st}.png', 'last_frame_path': f'{d}/still/{st}.png',
                            'duration': dur, 'resolution': '720p', 'prompt': f'{VIDEO_BASE} {mv} {VIDEO_TAIL}',
                            'save_as': f'{d}/raw/{a.outfit}__{c}_a.mp4'}
    json.dump(out, open(f'{d}/prompts.json', 'w'), indent=2)
    print('wrote', f'{d}/prompts.json')


def cmd_pad(a):
    from PIL import Image
    d = scratch(a)
    for st in STILL_POSE:
        j = src_json(st); v = os.path.normpath(os.path.join(G, st, j['source_files'][0]))
        sh(['ffmpeg', '-loglevel', 'error', '-y', '-i', v, '-vframes', '1', f'{d}/pad/{st}_src.png'])
        im = Image.open(f'{d}/pad/{st}_src.png').convert('RGB'); arr = np.asarray(im)
        ys, xs = np.where(arr.min(2) < 228); fy, cx = ys.max(), int(np.median(xs))
        ox, oy = round(cx - cx * K), round(fy - fy * K)
        cv = Image.new('RGB', im.size, 'white'); cv.paste(im.resize((round(im.width * K), round(im.height * K)), Image.LANCZOS), (ox, oy))
        cv.save(f'{d}/pad/{st}_pad.png'); json.dump(dict(K=K, ox=ox, oy=oy), open(f'{d}/pad/{st}_pad.json', 'w'))


def _legmask(m):
    """normalised lower-body silhouette (bbox height -> 100 px), centred on the torso, 60x120"""
    import cv2
    ys, xs = np.where(m)
    if len(ys) == 0:
        return np.zeros((60, 120), np.float32)
    t, b = ys.min(), ys.max(); s = 100.0 / max(1, b - t)
    mm = cv2.resize(m[t:b + 1].astype(np.float32), (max(1, round(m.shape[1] * s)), 101), interpolation=cv2.INTER_AREA)
    tor = mm[30:55]; cx = int(np.median(np.where(tor > 0.5)[1])) if (tor > 0.5).any() else mm.shape[1] // 2
    sub = mm[45:101]; out = np.zeros((60, 120), np.float32)
    pad = np.pad(sub, ((0, 0), (60, 60))); crop = pad[:, cx:cx + 120]
    out[:crop.shape[0], :crop.shape[1]] = crop
    return out


def pick_frames(src, video):
    from PIL import Image
    sj = src_json(src); fc = sj['frame_count']; step = (sj.get('source_frame_range') or {}).get('step') or 2
    shp = np.asarray(Image.open(f'{G}/{src}/{src}_sheet.png').convert('RGBA'))
    SM = [_legmask(shp[:, k * 400:(k + 1) * 400, 3] > 128) for k in range(fc)]
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', video, '-vf', 'scale=640:360', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'],
                         capture_output=True).stdout
    N = np.frombuffer(raw, np.uint8).reshape(-1, 360, 640, 3)
    NM = [_legmask(f.min(2) < 225) for f in N]
    iou = lambda x, y: float(np.minimum(x, y).sum() / max(np.maximum(x, y).sum(), 1e-6))
    P0 = fc * step; best = None
    for P in range(int(P0 * 0.75), int(P0 * 1.35) + 1):
        for s in range(1, len(N) - P - 1):     # skip frame 0 (the still itself)
            idx = [s + round(i * P / fc) for i in range(fc)]
            ph = np.mean([iou(NM[j], SM[k]) for k, j in enumerate(idx)]); lp = iou(NM[s], NM[s + P])
            sc = 0.6 * ph + 0.4 * lp
            if best is None or sc > best[0]:
                best = (sc, ph, lp, s, P, idx)
    sc, ph, lp, s, P, idx = best
    return dict(frames=[j + 1 for j in idx], s=s + 1, P=P, phase=round(ph, 3), loop=round(lp, 3))


def meta(take, src, outfit, mirrored_from=None):
    mp = f'{G}/manifest.json'; m = json.load(open(mp)); A = {x['name']: x for x in m['animations']}
    s, e = A[src], A[take]
    tags = [t for t in s.get('tags', []) if not t.startswith(('variant_of:', 'sit_base', 'lounge_base'))]
    for t in ('seasonal', f'outfit:{outfit}', f'season:{outfit}', f'outfit_of:{src}'):
        if t not in tags:
            tags.append(t)
    e['tags'] = tags
    for k in ('frame_count', 'fps', 'loop', 'facing', 'severity', 'system', 'jiggle_variant', 'frame_durations_ms', 'root_motion',
              'contact_frames', 'engine_springs', 'allure', 'body_anchor_x', 'anchor', 'baseline_y'):
        if k in s:
            e[k] = s[k]
    e.setdefault('severity', 0); e.setdefault('system', False); e['season'] = outfit; e['outfit'] = outfit
    open(mp, 'w').write(json.dumps(m, indent=2, ensure_ascii=False) + '\n')
    sj = src_json(src); tp = f'{G}/{take}/{take}.json'; tj = json.load(open(tp))
    for k in ('seat_y', 'seat_x_range', 'feet_lowest_y', 'frame_durations_ms', 'loop', 'fps', 'facing', 'severity', 'system',
              'jiggle_variant', 'root_motion', 'contact_frames'):
        if k in sj:
            tj[k] = sj[k]
    tj.update(tags=tags, season=outfit, outfit=outfit, outfit_of=src)
    tj['notes'] = (f'{outfit} outfit take of {src} (outfit_of): same move redrawn in the {outfit} outfit, Grok Imagine I2V from an '
                   f'{outfit} edit of {src}\'s source still, frames picked to match {src}\'s pose phase/timing '
                   '(tools/video-pipeline/outfit_locomotion.py); drawn in place of the source clip while the outfit is worn.')
    if mirrored_from:
        tj['mirrored_from'] = mirrored_from; tj['notes'] += f' Horizontal mirror of {mirrored_from} (x\' = 399 - x).'
    json.dump(tj, open(tp, 'w'), indent=2, ensure_ascii=False)


def matte_clean(take):
    sh(f'CC_REPO={WT} MC_JOBS=1 nice flock {LOCK} python3 tools/matte-clean/matte_clean.py assets/generated/{take}')


def cmd_build(a):
    d = scratch(a); c = a.clip; take = f'{a.outfit}__{c}'; raw = f'{d}/raw/{take}_a.mp4'
    sj = src_json(c); st = CLIPS[c][0]
    pk = pick_frames(c, raw); json.dump(pk, open(f'{d}/pick_{c}.json', 'w')); print(take, 'pick', pk)
    snap = str(sj.get('baseline_snap', '')); args = ['--build-arg=--snap'] if 'per_frame' in snap else []
    if 'within' in snap:   # e.g. run: only near-ground frames snap, real flight frames stay airborne
        args.append('--build-arg=--snap-thresh=' + str(int(float(snap.split('within')[1].split('px')[0]))))
    scale = round(sj['scale'] / json.load(open(f'{d}/pad/{st}_pad.json'))['K'], 4)
    cmd = (['flock', LOCK, 'nice', 'python3', 'tools/video-pipeline/new_pose.py', take, '--video', raw, '--start', '1', '--stop', '2',
            '--fps', str(sj['fps']), '--anchor-x', str((sj.get('anchor') or [200, 392])[0]), '--scale', str(scale), '--center', sj.get('centering', 'body_trend'), '--finalize', 'matte',
            '--to', 'finalize', '--build-arg=--frames=' + ','.join(map(str, pk['frames'])), '--build-arg=--facing=' + sj.get('facing', 'right')] + args)
    if sh(cmd).returncode:
        sys.exit(f'{take}: new_pose build failed')
    if sh(['flock', LOCK, 'python3', 'tools/video-pipeline/new_pose.py', take, '--from', 'copy', '--to', 'pack', '--repo', WT]).returncode:
        sys.exit(f'{take}: copy/pack failed')
    matte_clean(take); meta(take, c, a.outfit)


def cmd_mirror(a):
    from PIL import Image
    r = f'{a.outfit}__{a.clip}'; l = r[:-len('_right')] + '_left'; src = a.clip[:-len('_right')] + '_left'
    os.makedirs(f'{G}/{l}', exist_ok=True)
    s = Image.open(f'{G}/{r}/{r}_sheet.png').convert('RGBA'); out = Image.new('RGBA', s.size)
    for k in range(s.width // 400):
        out.paste(s.crop((k * 400, 0, k * 400 + 400, s.height)).transpose(Image.FLIP_LEFT_RIGHT), (k * 400, 0))
    out.save(f'{G}/{l}/{l}_sheet.png')
    j = json.loads(json.dumps(json.load(open(f'{G}/{r}/{r}.json'))).replace(r, l)); j.update(name=l, facing='left', mirrored_from=r)
    json.dump(j, open(f'{G}/{l}/{l}.json', 'w'), indent=2, ensure_ascii=False)
    if sh(['flock', LOCK, 'python3', 'tools/video-pipeline/new_pose.py', l, '--from', 'register', '--to', 'pack', '--repo', WT]).returncode:
        sys.exit(f'{l}: register/pack failed')
    meta(l, src, a.outfit, mirrored_from=r)


def takes(a):
    if a.clip:
        return [f'{a.outfit}__{a.clip}']
    return [f'{a.outfit}__{c}' for c in CLIPS] + [f'{a.outfit}__{c[:-6]}_left' for c in CLIPS]


def cmd_qa(a):
    bad = 0
    for t in takes(a):
        if not os.path.isdir(f'{G}/{t}'):
            print(t, 'MISSING'); bad += 1; continue
        q = sh(['python3', 'tools/video-pipeline/qa_all.py', '--white-edge', '--mp4', f'assets/generated/{t}'], capture_output=True, text=True)
        line = [x for x in q.stdout.splitlines() if x.startswith(t)]
        f = sh(f'FQA_ALL=1 python3 {FRINGEQA} seasonal {t} assets/generated/{t}', capture_output=True, text=True)
        fv = [json.loads(x) for x in f.stdout.splitlines() if x.startswith('{')]
        fq = fv[0].get('verdict') if fv else 'n/a'
        ok = bool(line) and ' OK ' in line[0] and fq != 'FAIL'
        bad += not ok
        print(f'{t}: qa_all {"OK" if line and " OK " in line[0] else "FAIL"} | fringeqa {fq}', (line[0][:160] if line else q.stdout[-200:]))
    sys.exit(1 if bad else 0)


def cmd_sheet(a):
    from PIL import Image, ImageDraw
    ts = [t for t in takes(a) if os.path.isdir(f'{G}/{t}')]
    W = 200; out = Image.new('RGB', (W * 3, W * len(ts)), (128, 128, 128)); dr = ImageDraw.Draw(out)
    for r, t in enumerate(ts):
        s = Image.open(f'{G}/{t}/{t}_sheet.png').convert('RGBA'); n = s.width // 400
        for c, k in enumerate((0, n // 2, n - 1)):
            fr = s.crop((k * 400, 0, k * 400 + 400, 400)).resize((W, W)); bg = Image.new('RGBA', (W, W), (128, 128, 128, 255))
            out.paste(Image.alpha_composite(bg, fr).convert('RGB'), (c * W, r * W))
        dr.text((4, r * W + 4), f'{t} ({n}f)', fill=(255, 255, 255))
    out.save(a.out); print('sheet', a.out, len(ts), 'clips')


def cmd_all(a):
    d = scratch(a)
    for c in CLIPS:
        if not os.path.exists(f'{d}/raw/{a.outfit}__{c}_a.mp4'):
            print('no raw take for', c); continue
        a.clip = c
        if not os.path.exists(f'{G}/{a.outfit}__{c}/{a.outfit}__{c}.mp4'):
            subprocess.run([sys.executable, __file__, 'build', '--outfit', a.outfit, '--clip', c, '--scratch', d])
        l = f'{a.outfit}__{c[:-6]}_left'
        if os.path.exists(f'{G}/{a.outfit}__{c}/{a.outfit}__{c}.mp4') and not os.path.exists(f'{G}/{l}/{l}.mp4'):
            subprocess.run([sys.executable, __file__, 'mirror', '--outfit', a.outfit, '--clip', c, '--scratch', d])
    a.clip = None
    subprocess.run([sys.executable, __file__, 'qa', '--outfit', a.outfit])
    a.out = a.out or f'/workspace/lillith/chat_shots/{a.outfit}_loco_contact.png'; cmd_sheet(a)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('step', choices=['prompts', 'pad', 'build', 'mirror', 'qa', 'sheet', 'all'])
    p.add_argument('--outfit', required=True); p.add_argument('--clip'); p.add_argument('--desc', default='the outfit worn in image 2')
    p.add_argument('--scratch'); p.add_argument('--out')
    a = p.parse_args()
    globals()['cmd_' + a.step](a)
