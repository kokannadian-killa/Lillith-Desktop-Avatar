"""Tests for tools/video-pipeline/user_import.py (the GUI's "add my own video" engine).

  python3 -m pytest -q -p no:cacheprovider tools/video-pipeline/tests      (or: python3 -m unittest discover)

Every test video is synthesised here (a few frames at 160x120); nothing big is committed. The importer runs
with --work-height 160 so a run takes ~20 s on one core. Needs ffmpeg/ffprobe with libx264, numpy, scipy,
opencv, Pillow; skipped when ffmpeg is missing.
"""
import json, os, shutil, signal, subprocess, sys, tempfile, time, unittest
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
TOOL = HERE.parent / 'user_import.py'
REPO = HERE.parent.parent.parent
sys.path.insert(0, str(HERE))
import synth  # noqa: E402

FF = shutil.which('ffmpeg'); FP = shutil.which('ffprobe')
STAGES = {'probe', 'decode', 'split', 'matte', 'clean', 'zoom', 'encode', 'qa'}
TINY = ['--work-height', '160', '--min-seconds', '0.9', '--max-ram-mb', '900']


def env_for(tmp):
    e = dict(os.environ, PYTHONDONTWRITEBYTECODE='1', TMPDIR=str(tmp), TEMP=str(tmp), TMP=str(tmp))
    e.pop('LILLITH_FFMPEG', None); e.pop('LILLITH_FFPROBE', None)
    return e


def run(args, env, timeout=600):
    p = subprocess.run([sys.executable, str(TOOL)] + [str(a) for a in args], capture_output=True, text=True, env=env, timeout=timeout)
    evs = [json.loads(l) for l in p.stdout.splitlines() if l.strip()]
    return p, evs


def tree(d):
    return {str(p.relative_to(d)): p.stat().st_mtime_ns for p in Path(d).rglob('*')}


@unittest.skipUnless(FF and FP, 'ffmpeg/ffprobe not installed')
class FullRun(unittest.TestCase):
    """One real run shared by the schema / split / confinement checks."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = Path(tempfile.mkdtemp(prefix='ui_test_'))
        cls.sandbox_tmp = cls.tmp / 'tmpdir'; cls.sandbox_tmp.mkdir()
        cls.video = cls.tmp / 'in' / 'my dance clip.mp4'; cls.video.parent.mkdir()
        # wave 1.2 s -> hold 0.6 s -> bounce 1.2 s -> scene cut -> sway 1.2 s
        synth.make(cls.video, FF, w=160, h=120, wave=1.2, hold=0.6, bounce=1.2, scene2=1.2)
        cls.out = cls.tmp / 'staging'
        cls.tools_before = tree(HERE.parent)
        cls.in_before = tree(cls.video.parent)
        cls.p, cls.evs = run(['--input', cls.video, '--out', cls.out, '--json-progress'] + TINY, env_for(cls.sandbox_tmp))

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def test_exit_and_done(self):
        self.assertEqual(self.p.returncode, 0, self.p.stderr[-2000:])
        self.assertEqual(self.evs[-1]['event'], 'done')
        cands = [e for e in self.evs if e['event'] == 'candidate']
        self.assertEqual(self.evs[-1]['candidates'], len(cands))

    def test_event_schema(self):
        last = -1
        for e in self.evs:
            self.assertIn(e['event'], {'progress', 'candidate', 'done', 'error'})
            if e['event'] == 'progress':
                self.assertEqual(set(e), {'event', 'stage', 'pct', 'msg', 'ts', 'elapsed_s'})
                self.assertIsInstance(e['ts'], float); self.assertLess(abs(e['ts'] - time.time()), 3600)
                self.assertIsInstance(e['elapsed_s'], float); self.assertGreaterEqual(e['elapsed_s'], 0.0)
                self.assertIn(e['stage'], STAGES)
                self.assertIsInstance(e['pct'], int); self.assertTrue(0 <= e['pct'] <= 100)
                self.assertGreaterEqual(e['pct'], last); last = e['pct']
                self.assertIsInstance(e['msg'], str)
            elif e['event'] == 'candidate':
                self.assertEqual(set(e), {'event', 'id', 'mp4', 'preview_png', 'frames', 'fps', 'qa', 'suggested_name'})
                self.assertTrue(Path(e['mp4']).is_absolute() and Path(e['mp4']).is_file())
                self.assertTrue(Path(e['preview_png']).is_absolute() and Path(e['preview_png']).is_file())
                self.assertEqual(e['fps'], 12); self.assertGreater(e['frames'], 0)
                self.assertEqual(set(e['qa']), {'pass', 'white_edge', 'fringe'})
                self.assertIsInstance(e['qa']['pass'], bool)
                self.assertTrue(e['suggested_name'].startswith('user_my_dance_clip_'))
        self.assertEqual(sum(e['event'] == 'error' for e in self.evs), 0)
        self.assertNotIn('error', [e['event'] for e in self.evs])

    def test_splits_into_movements(self):
        cands = [e for e in self.evs if e['event'] == 'candidate']
        self.assertGreaterEqual(len(cands), 3, [e['msg'] for e in self.evs if e['event'] == 'progress' and e['stage'] == 'split'])

    def test_clip_format(self):
        import numpy as np
        from PIL import Image
        for e in (e for e in self.evs if e['event'] == 'candidate'):
            d = Path(e['mp4']).parent; n = d.name
            js = json.loads((d / f'{n}.json').read_text())
            self.assertEqual((js['frame_count'], js['fps'], js['anchor'], js['baseline_y']), (e['frames'], 12, [200, 392], 392))
            sh = np.asarray(Image.open(d / js['sheet']).convert('RGBA'))
            self.assertEqual(sh.shape, (400, 400 * e['frames'], 4))
            self.assertFalse(sh[393:, :, 3].any(), 'pixels below the baseline')
            pr = subprocess.run([FP, '-v', 'error', '-select_streams', 'v:0', '-count_frames', '-show_entries',
                                 'stream=width,height,nb_read_frames,codec_name', '-of', 'json', e['mp4']], capture_output=True, text=True)
            st = json.loads(pr.stdout)['streams'][0]
            self.assertEqual((st['codec_name'], st['width'], st['height'], int(st['nb_read_frames'])), ('h264', 800, 400, e['frames']))
            if e['frames'] >= 12:
                self.assertGreater(max(js['cleavage_zoom']['zoom_per_frame']), 1.5)
                self.assertEqual(js['cleavage_zoom']['zoom_per_frame'][0], 1.0)
                self.assertEqual(js['cleavage_zoom']['zoom_per_frame'][-1], 1.0)
        self.assertTrue(any(e['frames'] >= 12 for e in self.evs if e['event'] == 'candidate'), 'no movement long enough to zoom')

    def test_writes_only_inside_out(self):
        self.assertEqual(tree(HERE.parent), self.tools_before, 'files changed next to the tools')
        self.assertEqual(tree(self.video.parent), self.in_before, 'files changed next to the input')
        self.assertEqual(list(self.sandbox_tmp.iterdir()), [], 'temp files left in TMPDIR')
        self.assertEqual(sorted(p.name for p in self.tmp.iterdir()), ['in', 'staging', 'tmpdir'])
        self.assertFalse((self.out / '.user_import_work').exists(), 'work dir left behind')

    def test_ram_cap(self):
        peak = self.evs[-1].get('peak_rss_mb')
        self.assertIsInstance(peak, int)
        self.assertLess(peak, 900 - 150)


@unittest.skipUnless(FF and FP, 'ffmpeg/ffprobe not installed')
class Edges(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix='ui_edge_'))
        self.video = self.tmp / 'clip.mp4'
        synth.make(self.video, FF, w=160, h=120, wave=1.0, hold=0.4, bounce=1.0, scene2=1.0)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_ram_cap_too_low_is_an_error(self):
        p, evs = run(['--input', self.video, '--out', self.tmp / 'o', '--json-progress', '--max-ram-mb', '60'], env_for(self.tmp))
        self.assertEqual(p.returncode, 1)
        self.assertEqual(evs[-1]['event'], 'error'); self.assertIn('max-ram-mb', evs[-1]['msg'])
        self.assertFalse((self.tmp / 'o').exists())

    def test_ram_stays_under_cap(self):
        """the whole child tree (importer + ffmpeg) stays under --max-ram-mb (Linux: ru_maxrss of children)."""
        try:
            import resource
        except ImportError:
            self.skipTest('no resource module')
        code = ('import resource,subprocess,sys;'
                f'r=subprocess.run([sys.executable,{str(TOOL)!r},"--input",{str(self.video)!r},"--out",{str(self.tmp / "o")!r},'
                '"--json-progress","--work-height","160","--min-seconds","0.9","--max-ram-mb","700"],capture_output=True);'
                'print(r.returncode, resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)')
        p = subprocess.run([sys.executable, '-c', code], capture_output=True, text=True, env=env_for(self.tmp), timeout=600)
        rc, kb = p.stdout.split()
        self.assertEqual(rc, '0', p.stderr)
        self.assertLess(int(kb) / 1024, 700)

    def test_missing_ffmpeg(self):
        e = env_for(self.tmp); empty = self.tmp / 'empty'; empty.mkdir(); e['PATH'] = str(empty)
        p, evs = run(['--input', self.video, '--out', self.tmp / 'o', '--json-progress'], e)
        self.assertEqual(p.returncode, 1)
        self.assertEqual(evs[-1]['event'], 'error')
        self.assertIn('ffmpeg', evs[-1]['msg']); self.assertIn('--ffmpeg', evs[-1]['msg'])
        self.assertFalse((self.tmp / 'o').exists())

    def test_ffmpeg_flags(self):
        """--ffmpeg/--ffprobe as files (path with spaces, as in C:\\Program Files\\...) or as their bin folder."""
        b = self.tmp / 'Lillith Desktop' / 'bin'; b.mkdir(parents=True)
        for n, src in (('ffmpeg', FF), ('ffprobe', FP)):
            shutil.copy2(src, b / n)  # a real copy, like the bundled bin\ffmpeg.exe
        e = env_for(self.tmp); empty = self.tmp / 'empty'; empty.mkdir(); e['PATH'] = str(empty)
        sys.path.insert(0, str(TOOL.parent))
        import user_import as ui
        A = type('A', (), {})
        a = A(); a.ffmpeg, a.ffprobe = str(b / 'ffmpeg'), None
        old = os.environ.get('PATH'); os.environ['PATH'] = str(empty)
        try:
            self.assertEqual(ui.find_tools(a), (str((b / 'ffmpeg').resolve()), str((b / 'ffprobe').resolve())))  # ffprobe found next to ffmpeg
            a.ffmpeg, a.ffprobe = str(b), str(b)
            self.assertEqual(ui.find_tools(a), (str((b / 'ffmpeg').resolve()), str((b / 'ffprobe').resolve())))
            a.ffmpeg = str(self.tmp / 'nope' / 'ffmpeg.exe')
            with self.assertRaises(ui.Fail):
                ui.find_tools(a)
        finally:
            os.environ['PATH'] = old
        # and a real (tiny) probe through the flag with PATH empty: gets past probe/split
        p, evs = run(['--input', self.video, '--out', self.tmp / 'o', '--json-progress', '--ffmpeg', b / 'ffmpeg',
                      '--ffprobe', b / 'ffprobe', '--max-ram-mb', '60000', '--work-height', '160', '--max-candidates', '1',
                      '--min-seconds', '0.9'], e)
        self.assertEqual(p.returncode, 0, p.stderr[-1500:])
        self.assertEqual(evs[-1]['event'], 'done')

    def test_bad_input(self):
        bad = self.tmp / 'notes.txt'; bad.write_text('x')
        p, evs = run(['--input', bad, '--out', self.tmp / 'o', '--json-progress'], env_for(self.tmp))
        self.assertEqual((p.returncode, evs[-1]['event']), (1, 'error'))
        broken = self.tmp / 'broken.mp4'; broken.write_bytes(b'\0' * 2048)
        p, evs = run(['--input', broken, '--out', self.tmp / 'o', '--json-progress'], env_for(self.tmp))
        self.assertEqual((p.returncode, evs[-1]['event']), (1, 'error'))

    def _cancel(self, out):
        kw = {}
        if os.name == 'nt':
            kw['creationflags'] = subprocess.CREATE_NEW_PROCESS_GROUP
        p = subprocess.Popen([sys.executable, str(TOOL), '--input', str(self.video), '--out', str(out), '--json-progress'] + TINY,
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=env_for(self.tmp), **kw)
        for line in p.stdout:
            ev = json.loads(line)
            if ev['event'] == 'progress' and ev['stage'] in ('matte', 'zoom', 'clean'):
                break
        else:
            self.fail('never reached the matte stage')
        t0 = time.monotonic()
        p.send_signal(signal.CTRL_BREAK_EVENT if os.name == 'nt' else signal.SIGTERM)
        rc = p.wait(timeout=10)
        dt = time.monotonic() - t0
        p.stdout.close()
        self.assertEqual(rc, 130)
        self.assertLess(dt, 1.5)
        return dt

    def test_cancel_removes_new_staging(self):
        out = self.tmp / 'o'
        self._cancel(out)
        self.assertFalse(out.exists())

    def test_cancel_keeps_existing_files(self):
        out = self.tmp / 'existing'; out.mkdir(); (out / 'keep.txt').write_text('mine')
        self._cancel(out)
        self.assertEqual(sorted(p.name for p in out.iterdir()), ['keep.txt'])


class Units(unittest.TestCase):
    def test_zoom_curve(self):
        sys.path.insert(0, str(TOOL.parent))
        import user_import as ui
        zs, us, ks = ui.zoom_curve(40, 1.8)
        self.assertEqual((zs[0], zs[-1], max(zs)), (1.0, 1.0, 1.8))
        self.assertEqual(ks, sorted(ks))
        self.assertEqual(ui.zoom_curve(8, 1.8)[2], None)
        self.assertEqual(ui.slug('My Dance (final).MOV'), 'my_dance_final_mov')

    def test_holefill_fills_enclosed_highlight(self):
        import numpy as np
        sys.path.insert(0, str(TOOL.parent))
        import cellfix
        c = np.zeros((400, 400, 4), np.uint8); c[100:300, 100:300] = (200, 50, 120, 255)
        c[190:196, 190:196] = 0  # punched highlight
        out, n = cellfix.holefill(c)
        self.assertEqual(n, 36); self.assertTrue((out[100:300, 100:300, 3] == 255).all())

    def test_model_lookup_order(self):
        from pathlib import PureWindowsPath
        sys.path.insert(0, str(TOOL.parent))
        import user_import as ui
        tmp = Path(tempfile.mkdtemp(prefix='vimport_model_'))
        try:
            home = tmp / 'home'; env = {'U2NET_HOME': str(tmp / 'u2')}
            flag = tmp / 'mine.onnx'
            bund = tmp / 'install' / 'models' / 'rembg' / 'isnet-anime.onnx'
            here = tmp / 'install' / 'tools' / 'video-pipeline'
            kw = dict(here=here, posix=False)       # no /opt lookup: the real box may have one
            beside = tmp / 'install' / 'models' / 'isnet-anime.onnx'
            user = home / 'AppData' / 'Local' / 'lillith' / 'models'
            exp = [flag, bund, beside, user / 'rembg' / 'isnet-anime.onnx', user / 'isnet-anime.onnx',
                   home / '.rembg' / 'models' / 'isnet-anime' / 'isnet-anime.onnx',
                   home / '.u2net' / 'isnet-anime.onnx', tmp / 'u2' / 'isnet-anime.onnx']
            self.assertEqual(ui.model_candidates(str(flag), env, home, **kw), exp)
            self.assertEqual(ui.model_candidates(str(tmp / 'dir'), {}, home, **kw)[0], tmp / 'dir' / 'isnet-anime.onnx')
            self.assertEqual(ui.find_model(str(flag), env, home, **kw), (None, exp))   # nothing exists: None + every path tried
            for want in reversed(exp):          # create from the lowest priority up: the highest present always wins
                want.parent.mkdir(parents=True, exist_ok=True); want.write_bytes(b'x')
                self.assertEqual(ui.find_model(str(flag), env, home, **kw)[0], want.resolve())
            # Windows: the default comes from the pathlib home (%USERPROFILE%), never a hard-coded ~
            wh = PureWindowsPath(r'C:\Users\Ko Kannadian')
            c = ui.model_candidates(None, {}, wh, here=False, posix=False)
            self.assertEqual(c[-2:], [PureWindowsPath(r'C:\Users\Ko Kannadian\.rembg\models\isnet-anime\isnet-anime.onnx'),
                                      PureWindowsPath(r'C:\Users\Ko Kannadian\.u2net\isnet-anime.onnx')])
            old = ui.Path.home
            try:
                ui.Path.home = classmethod(lambda cls: home)
                self.assertEqual(ui.model_candidates(None, {}, here=False, posix=False)[-1], exp[-2])
            finally:
                ui.Path.home = old
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_pocketfill_enclosed_vs_open(self):
        import numpy as np
        sys.path.insert(0, str(TOOL.parent))
        import cellfix
        raw = np.zeros((400, 400, 4), np.uint8); raw[100:300, 100:300] = (200, 120, 110, 255)
        raw[150:160, 200:210] = (250, 240, 235, 255)          # a skin highlight inside the body
        raw[100:300, 240:250, 3] = 0                          # a real gap (arm/body) that is clear in the raw matte
        cell = raw.copy()
        cell[150:160, 200:210] = 0                            # matte-clean punched the highlight (100 px > holefill's 80)
        out, st = cellfix.pocketfill(cell, raw)
        self.assertEqual(st['pocketfill_px'], 100)
        self.assertTrue((out[150:160, 200:210, 3] == 255).all())
        self.assertTrue((out[150:160, 200:210, :3] == raw[150:160, 200:210, :3]).all())
        self.assertTrue((out[100:300, 240:250, 3] == 0).all())    # the open gap stays open
        # an enclosed gap that was already clear in the raw matte stays open too
        raw2 = raw.copy(); raw2[200:230, 150:180, 3] = 0; cell2 = raw2.copy()
        out2, st2 = cellfix.pocketfill(cell2, raw2)
        self.assertEqual(st2['pocketfill_px'], 0); self.assertTrue((out2[200:230, 150:180, 3] == 0).all())
        # backdrop-white seen through a hole ringed by darker cloth: a real gap, left clear
        raw3 = raw.copy(); raw3[100:300, 100:240, :3] = (40, 30, 60); raw3[180:190, 150:160] = (250, 250, 250, 255)
        cell3 = raw3.copy(); cell3[180:190, 150:160] = 0
        out3, st3 = cellfix.pocketfill(cell3, raw3)
        self.assertEqual(st3['pocketfill_px'], 0); self.assertEqual(st3['pocket_skipped_px'], 100)
        # and post() with raw does the same, without raw it does not
        self.assertEqual(cellfix.post(cell, raw=raw)[1]['pocketfill_px'], 100)
        self.assertEqual(cellfix.post(cell)[1]['pocketfill_px'], 0)

    def test_fit_placement_wide_figure(self):
        sys.path.insert(0, str(TOOL.parent))
        import user_import as ui
        # standing (tall, narrow): keeps the shipped 0.54 and the body point
        S, cx, how = ui.fit_placement(0.54, 30, 700, 500, 800, 650)
        self.assertEqual((S, cx, how), (0.54, 650.0, 'fixed'))
        # lying (1250 px wide at 720 p): shrinks once so the whole bbox fits, never above 0.54
        S, cx, how = ui.fit_placement(0.54, 300, 700, 20, 1269, 400)
        self.assertEqual(how, 'fit_width'); self.assertLess(S, 0.54)
        left = ui.ANCHOR_X + (20 - cx) * S; right = ui.ANCHOR_X + (1269 + 1 - cx) * S
        self.assertGreaterEqual(left, ui.FIT_MARGIN - 0.01); self.assertLessEqual(right, ui.CANVAS - ui.FIT_MARGIN + 0.01)
        bottom = ui.BASELINE  # low row sits on the baseline; the top must stay on the canvas
        self.assertGreaterEqual(bottom - (700 - 300 + 1) * S, 0)
        # too tall: fit_height
        S, cx, how = ui.fit_placement(0.54, 0, 1400, 600, 800, 700)
        self.assertEqual(how, 'fit_height'); self.assertLessEqual(1401 * S, ui.BASELINE - 6 + 1e-9)
        # fits at 0.54 but off-centre: same scale, body point moved
        S, cx, how = ui.fit_placement(0.54, 300, 700, 100, 700, 650)
        self.assertEqual((S, how), (0.54, 'shifted'))

    def test_tree_rss_counts_children(self):
        sys.path.insert(0, str(TOOL.parent))
        import user_import as ui
        code = "import sys,time; b=bytearray(220*1024*1024); b[::4096]=b'x'*len(b[::4096]); print('ok',flush=True); time.sleep(30)"
        base = ui.tree_rss_mb()
        smp = ui.TreeSampler(period=0.05).start()
        p = subprocess.Popen([sys.executable, '-c', code], stdout=subprocess.PIPE, text=True)
        try:
            self.assertEqual(p.stdout.readline().strip(), 'ok')
            time.sleep(0.4)
            self.assertGreater(ui.tree_rss_mb() - base, 180)
        finally:
            p.kill(); p.wait(); p.stdout.close()
        peak = smp.stop()
        self.assertGreater(peak - base, 180)          # the sampler caught the child's 220 MB
        self.assertLess(ui.rss_mb(), base + 180)      # the importer itself never held it


class CloseLoopHelpers(unittest.TestCase):
    """No ffmpeg: loop-close + temporal matte helpers on synthetic cells."""

    @staticmethod
    def _ui():
        sys.path.insert(0, str(TOOL.parent))
        import user_import
        return user_import

    @staticmethod
    def _rect(x0, y0, x1, y1, col=(200, 160, 140), a=255):
        import numpy as np
        c = np.zeros((400, 400, 4), np.uint8); c[y0:y1, x0:x1, :3] = col; c[y0:y1, x0:x1, 3] = a
        return c

    @staticmethod
    def _body():
        import numpy as np, cv2
        c = np.zeros((400, 400, 4), np.uint8)
        cv2.ellipse(c, (200, 250), (60, 130), 0, 0, 360, (200, 160, 140, 255), -1)
        cv2.circle(c, (200, 80), 40, (220, 180, 160, 255), -1)
        return c

    def test_close_when_ends_match(self):
        ui = self._ui()
        cells = [self._rect(150, 100, 250, 300) for _ in range(20)]
        out, looping = ui.close_loop_if_near(cells)
        self.assertTrue(looping)
        self.assertEqual(len(out), 20)

    def test_one_shot_when_ends_differ(self):
        ui = self._ui()
        cells = [self._rect(150, 100, 250, 300) for _ in range(20)]
        cells[-1] = self._rect(20, 20, 80, 80, (10, 10, 10))
        out, looping = ui.close_loop_if_near(cells)
        self.assertFalse(looping)
        for a, b in zip(out, cells):
            self.assertTrue((a == b).all())          # one-shot output is untouched

    def test_crossfade_weight_grows_toward_the_end(self):
        import numpy as np
        ui = self._ui()
        cells = [self._rect(150, 100, 250, 300, (100, 100, 100)) for _ in range(20)]
        # tail drifts but stays near frame 0; last frame is close to frame 0
        for k, v in zip(range(16, 20), (116, 114, 112, 110)):
            cells[k] = self._rect(150, 100, 250, 300, (v, v, v))
        out, looping = ui.close_loop_if_near(cells)
        self.assertTrue(looping)
        w = []
        for k in range(16, 20):
            o, v = int(out[k][200, 200, 0]), int(cells[k][200, 200, 0])
            w.append((v - o) / (v - 100))             # share of frame 0 mixed in
        self.assertEqual(w, sorted(w), w)             # grows toward the end
        self.assertGreater(w[-1], w[0])
        self.assertAlmostEqual(w[-1], 0.8, delta=0.05)  # last frame is closest to frame 0
        self.assertAlmostEqual(w[0], 0.2, delta=0.05)
        for k in range(0, 16):
            self.assertTrue((out[k] == cells[k]).all())

    def test_moved_hand_does_not_pass_as_match(self):
        import cv2
        ui = self._ui()
        for w in (8, 12, 24):
            cells = [self._body() for _ in range(20)]
            a = self._body(); cv2.rectangle(a, (138 - w, 200), (138, 200 + w), (220, 180, 160, 255), -1)
            b = self._body(); cv2.rectangle(b, (262, 200), (262 + w, 200 + w), (220, 180, 160, 255), -1)
            cells[0], cells[-1] = a, b
            mean, local = ui.seam_distance(a, b)
            self.assertLessEqual(mean, 18.0, (w, mean))   # the old mean-only check would have closed this
            _, looping = ui.close_loop_if_near(cells)
            self.assertFalse(looping, (w, mean, local))

    def test_small_shift_still_closes(self):
        import numpy as np
        ui = self._ui()
        cells = [self._body() for _ in range(20)]
        cells[-1] = np.roll(self._body(), 1, axis=1)
        _, looping = ui.close_loop_if_near(cells)
        self.assertTrue(looping)

    def test_zoomed_tail_frame_is_not_dragged_to_frame_0(self):
        import cv2
        ui = self._ui()
        body = self._body()
        cells = [body.copy() for _ in range(16)]
        # cleavage zoom still easing out 4 frames from the end (N=16: zoom 1.4 there), ends match
        M = cv2.getRotationMatrix2D((200, 200), 0, 1.4)
        cells[12] = cv2.warpAffine(body, M, (400, 400), flags=cv2.INTER_LINEAR)
        out, looping = ui.close_loop_if_near(cells)
        self.assertTrue(looping)
        self.assertTrue((out[12] == cells[12]).all())
        self.assertEqual(len(out), 16)

    def test_temporal_never_eats_coverage(self):
        ui = self._ui()
        cells = [self._rect(100, 100, 200, 200, (180, 180, 180), 200) for _ in range(5)]
        cells[2][150:160, 150:160, 3] = 255  # brighter coverage mid
        out = ui.temporal_matte_smooth(cells)
        self.assertGreaterEqual(int(out[2][155, 155, 3]), 255)
        for k in range(5):
            self.assertTrue((out[k][..., 3] >= cells[k][..., 3]).all())

    def test_no_ghosting_on_a_moving_shape(self):
        import numpy as np
        ui = self._ui()
        cells = []
        for k in range(6):
            c = self._rect(150, 100, 250, 300)
            c[200:230, 40 + 30 * k:60 + 30 * k, :3] = (220, 180, 160); c[200:230, 40 + 30 * k:60 + 30 * k, 3] = 255
            cells.append(c)
        # interior colour changes every frame
        for k, c in enumerate(cells):
            c[150:170, 180:220, :3] = (100 + 30 * k, 100, 100)
        out = ui.temporal_matte_smooth(cells)
        for k in range(6):
            self.assertTrue((out[k] == cells[k]).all(), k)   # no 25% trail, no interior blur
        self.assertEqual(len(out), 6)

    def test_single_frame_dropout_is_filled(self):
        ui = self._ui()
        cells = [self._rect(150, 100, 250, 300) for _ in range(5)]
        cells[2][180:190, 180:190, :] = 0                     # one-frame interior matte hole
        cells[2][250:256, 200:206, 3] = 100                   # one-frame partial dropout
        out = ui.temporal_matte_smooth(cells)
        self.assertGreaterEqual(int(out[2][185, 185, 3]), 250)
        self.assertTrue((abs(out[2][185, 185, :3].astype(int) - [200, 160, 140]) <= 2).all())
        self.assertEqual(int(out[2][252, 202, 3]), 100)        # partial alpha is never raised
        for k in (0, 1, 3, 4):
            self.assertTrue((out[k] == cells[k]).all())

    def test_outline_gaps_and_outside_background_are_not_filled(self):
        import numpy as np, cv2
        ui = self._ui()
        def figure(notch):
            c = self._body()
            cv2.rectangle(c, (262, 150), (282, 300), (60, 40, 60, 255), -1)   # arm beside the body
            cv2.rectangle(c, (250, 290), (282, 305), (60, 40, 60, 255), -1)   # hand closes the gap at the bottom
            if notch:
                c[240:250, 140:146, :] = 0                                     # bite from outside into the body edge
            return c
        cells = [figure(False) for _ in range(5)]
        cells[2] = figure(True)
        # one-frame loss of the arm/body gap edge and an outside bite: neighbours agree, centre differs
        gap = np.zeros((400, 400), bool); gap[200:230, 251:261] = True
        cells[2][gap] = 0
        out = ui.temporal_matte_smooth(cells)
        self.assertTrue((out[2][gap] == cells[2][gap]).all())          # enclosed gap between arm and body stays open
        self.assertTrue((out[2][240:250, 140:146] == 0).all())         # outside background is never filled


    def test_partial_alpha_edges_are_not_raised(self):
        ui = self._ui()
        cells = [self._rect(150, 100, 250, 300) for _ in range(5)]
        cells[2][180:220, 150, 3] = 90                         # soft pixel on the left outline
        cells[2][180:220, 249, 3] = 140                        # soft pixel on the right outline
        out = ui.temporal_matte_smooth(cells)
        self.assertTrue((out[2] == cells[2]).all())

    def test_hair_face_gap_is_not_filled(self):
        """A narrow enclosed gap whose neighbours stay open, except one flickered pixel, stays open."""
        import numpy as np
        ui = self._ui()
        def figure():
            c = self._rect(120, 80, 280, 340)
            c[150:190, 170:176, :] = 0                         # gap between hair and face
            return c
        cells = [figure() for _ in range(5)]
        # neighbours keep the gap; only the top pixel of the gap is covered there, and missing here
        cells[1][150, 170:176, :] = cells[1][140, 170:176, :]
        cells[3][150, 170:176, :] = cells[3][140, 170:176, :]
        out = ui.temporal_matte_smooth(cells)
        self.assertTrue((out[2][150:190, 170:176] == cells[2][150:190, 170:176]).all())


if __name__ == '__main__':
    unittest.main()
