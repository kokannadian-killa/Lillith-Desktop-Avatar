"""numpy-only DSP for Lillith's cloned voice ("polish" chain) + helpers shared with the P1 chain.

Pure numpy on purpose: identical on Linux, Windows (no ffmpeg needed) and portable to Android (Kotlin/Rust).
  polish():  trim -> HPF 90 Hz -> gentle laptop EQ (-1.5 dB @250, +1.5 dB @3 kHz, -3 dB shelf > 9 kHz)
             -> STFT de-esser (5-10 kHz, max -6 dB) -> partial loudness match (-17 LUFS-ish) -> limiter
             -> 8 ms fades.  No pitch shifting, no reverb: the clone already sounds like Ko's sample.
"""
import numpy as np

# --------------------------------------------------------------------------- basic helpers


def fade(a, sr, ms_in=8.0, ms_out=12.0):
    a = np.asarray(a, np.float32).copy()
    ni, no = min(len(a), int(sr * ms_in / 1000)), min(len(a), int(sr * ms_out / 1000))
    if ni > 1:
        a[:ni] *= np.sin(np.linspace(0, np.pi / 2, ni)) ** 2
    if no > 1:
        a[-no:] *= np.cos(np.linspace(0, np.pi / 2, no)) ** 2
    return a


def trim(a, sr, thresh_db=-48.0, pre_ms=40.0, post_ms=90.0):
    """Drop leading/trailing near-silence but keep breath-room so starts/ends never sound clipped."""
    if len(a) == 0:
        return a
    hop = max(1, int(sr * 0.005))
    n = len(a) // hop
    if n < 2:
        return a
    e = np.sqrt(np.mean(a[: n * hop].reshape(n, hop) ** 2, axis=1) + 1e-12)
    ref = np.percentile(e, 95)
    on = np.nonzero(20 * np.log10(e / (ref + 1e-12) + 1e-12) > thresh_db)[0]
    if not len(on):
        return a
    s = max(0, on[0] * hop - int(sr * pre_ms / 1000))
    t = min(len(a), (on[-1] + 1) * hop + int(sr * post_ms / 1000))
    return a[s:t]


def crossfade_concat(blocks, sr, ms=6.0):
    """Join streamed decoder blocks with a tiny equal-power crossfade (no clicks at block seams)."""
    blocks = [np.asarray(b, np.float32) for b in blocks if len(b)]
    if not blocks:
        return np.zeros(0, np.float32)
    out = blocks[0]
    n = int(sr * ms / 1000)
    for b in blocks[1:]:
        k = min(n, len(out), len(b))
        if k < 2:
            out = np.concatenate([out, b])
            continue
        w = np.linspace(0, np.pi / 2, k)
        mid = out[-k:] * np.cos(w) + b[:k] * np.sin(w)
        out = np.concatenate([out[:-k], mid, b[k:]])
    return out


def gap(sr, seconds, room_db=None, rng=None):
    n = int(sr * max(0.0, seconds))
    if room_db is None:
        return np.zeros(n, np.float32)
    rng = rng or np.random.default_rng(0)
    w = rng.standard_normal(n)
    # cheap pink-ish noise (one-pole lowpass of white)
    y = np.empty(n)
    acc = 0.0
    for i, v in enumerate(w):
        acc = 0.98 * acc + 0.02 * v
        y[i] = acc
    y /= (np.sqrt(np.mean(y ** 2)) + 1e-9)
    return (y * 10 ** (room_db / 20)).astype(np.float32)


# --------------------------------------------------------------------------- frequency-domain EQ


def _bell_db(f, f0, q, g_db):
    # smooth log-frequency bell (good enough for broad tonal moves)
    bw = 1.0 / max(q, 1e-3)
    x = np.log2(np.maximum(f, 1.0) / f0) / bw
    return g_db * np.exp(-0.5 * (2.0 * x) ** 2)


def _shelf_db(f, f0, g_db, slope_oct=1.0):
    x = np.log2(np.maximum(f, 1.0) / f0) / slope_oct
    return g_db / (1.0 + np.exp(-4.0 * x))


def eq_curve(f, highpass=90.0, bells=((250, 1.0, -1.5), (3000, 0.9, 1.5)), hishelf=(9000, -3.0)):
    db = np.zeros_like(f, dtype=np.float64)
    for f0, q, g in bells:
        db += _bell_db(f, f0, q, g)
    if hishelf:
        db += _shelf_db(f, hishelf[0], hishelf[1])
    mag = 10 ** (db / 20)
    if highpass:
        r = (np.maximum(f, 1e-3) / highpass) ** 2   # 2nd-order Butterworth magnitude
        mag *= r / np.sqrt(1 + r ** 2)
    return mag


def stft(x, n=1024, hop=256):
    w = np.hanning(n).astype(np.float32)
    pad = np.concatenate([np.zeros(n, np.float32), x, np.zeros(n, np.float32)])
    frames = 1 + (len(pad) - n) // hop
    idx = np.arange(n)[None, :] + hop * np.arange(frames)[:, None]
    return np.fft.rfft(pad[idx] * w, axis=1), w, len(pad)


def istft(X, w, n_pad, x_len, n=1024, hop=256):
    fr = np.fft.irfft(X, n, axis=1) * w
    out = np.zeros(n_pad, np.float64)
    norm = np.zeros(n_pad, np.float64)
    for i in range(fr.shape[0]):
        out[i * hop:i * hop + n] += fr[i]
        norm[i * hop:i * hop + n] += w ** 2
    out /= np.maximum(norm, 1e-6)
    return out[n:n + x_len].astype(np.float32)


def eq_deess(x, sr, highpass=90.0, bells=((250, 1.0, -1.5), (3000, 0.9, 1.5)), hishelf=(9000, -3.0),
             deess_db=6.0, deess_band=(5000, 10000), deess_thresh=0.35):
    """Static EQ + dynamic de-esser in one STFT pass (zero-phase, no ringing on short chunks)."""
    if len(x) < 256:
        return x
    n, hop = 1024, 256
    X, w, n_pad = stft(x, n, hop)
    f = np.fft.rfftfreq(n, 1 / sr)
    X *= eq_curve(f, highpass, bells, hishelf)[None, :]
    if deess_db > 0:
        band = (f >= deess_band[0]) & (f <= deess_band[1])
        p = np.abs(X) ** 2
        ratio = p[:, band].sum(1) / (p.sum(1) + 1e-12)       # share of energy in the 's' band
        loud = p.sum(1) > 1e-4 * p.sum(1).max()
        over = np.clip((ratio - deess_thresh) / (1 - deess_thresh), 0, 1) * loud
        # smooth over ~20 ms so it never pumps
        k = np.ones(3) / 3
        over = np.convolve(over, k, mode="same")
        g = 10 ** (-deess_db * over / 20)
        X[:, band] *= g[:, None]
    return istft(X, w, n_pad, len(x), n, hop)


# --------------------------------------------------------------------------- loudness


def loudness(x, sr):
    """Approximate integrated loudness (gated RMS with a crude K-weighting tilt), in 'LUFS'."""
    if len(x) < sr // 10:
        return None
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / sr)
    X = X * (10 ** (_shelf_db(f, 1500, 4.0) / 20)) * eq_curve(f, 60, (), None)
    y = np.fft.irfft(X, len(x))
    b = int(0.4 * sr)
    hop = b // 4
    if len(y) < b:
        e = np.array([np.mean(y ** 2)])
    else:
        e = np.array([np.mean(y[i:i + b] ** 2) for i in range(0, len(y) - b + 1, hop)])
    e = e[e > 10 ** (-70 / 10)]
    if not len(e):
        return None
    rel = np.mean(e) * 10 ** (-10 / 10)
    e = e[e > rel]
    return float(-0.691 + 10 * np.log10(np.mean(e)))


def limit(y, sr, ceiling, look_ms=4.0, release_ms=60.0):
    from numpy.lib.stride_tricks import sliding_window_view as swv
    w = max(3, int(look_ms * sr / 1000) | 1)
    env = np.abs(y)
    if not len(y) or env.max() <= ceiling:
        return y
    pad = np.pad(env, (w // 2, w // 2), mode="edge")
    peak = swv(pad, w).max(axis=1)
    g = np.minimum(1.0, ceiling / np.maximum(peak, 1e-9))
    r = max(3, int(release_ms * sr / 1000) | 1)
    g = swv(np.pad(g, (r - 1, 0), mode="edge"), r).min(axis=1)
    g = np.convolve(np.pad(g, (w // 2, w // 2), mode="edge"), np.ones(w) / w, mode="valid")
    return np.clip(y * g, -ceiling, ceiling)


def polish(a, sr, lufs=-17.0, true_peak=-1.5, highpass=90.0, bells=((250, 1.0, -1.5), (3000, 0.9, 1.5)),
           hishelf=(9000, -3.0), deess_db=6.0, ref_gain_db=None):
    """Full 'lillith' chain for one sentence. ref_gain_db: reuse an utterance-level gain so all
    sentences of a reply sit at the same level (natural dynamics instead of per-sentence AGC)."""
    a = trim(np.asarray(a, np.float32), sr)
    if not len(a):
        return a, ref_gain_db
    y = eq_deess(a, sr, highpass, bells, hishelf, deess_db)
    if ref_gain_db is None:
        L = loudness(y, sr)
        ref_gain_db = 0.0 if L is None else float(np.clip(lufs - L, -18, 18))
    y = y * 10 ** (ref_gain_db / 20)
    y = limit(y, sr, 10 ** (true_peak / 20))
    return fade(y, sr), ref_gain_db


# --------------------------------------------------------------------------- pitch (YIN, from voice_samples/f0.py)


def median_f0(a, sr, fmin=120, fmax=600):
    """Median F0 in Hz - same YIN-style logic as voice_samples/f0.py (40 ms frames, 10 ms hop,
    threshold 0.15, frames under 3% of peak skipped), vectorised per frame."""
    from numpy.lib.stride_tricks import sliding_window_view as swv
    a = np.asarray(a, np.float64)
    fl, hop = int(0.04 * sr), int(0.01 * sr)
    lo, hi = int(sr / fmax), int(sr / fmin)
    thr = 0.03 * (np.max(np.abs(a)) if len(a) else 0)
    f0 = []
    for i in range(0, len(a) - fl - hi, hop):
        x = a[i:i + fl + hi]
        if np.sqrt(np.mean(x[:fl] ** 2)) < thr:
            continue
        lag = swv(x[1:], fl)[:hi]
        d = np.sum((x[:fl][None, :] - lag) ** 2, axis=1)
        c = d / (np.cumsum(d) / np.arange(1, hi + 1) + 1e-12)
        cand = np.where(c[lo - 1:] < 0.15)[0]
        if len(cand):
            f0.append(sr / (cand[0] + lo))
    return (float(np.median(f0)) if f0 else 0.0), len(f0)


# --------------------------------------------------------------------------- lipsync


def envelope(a, sr, fps=30, ref=None):
    """RMS per 1/fps frame -> [[t_ms, rms0..1], ...]; ref = utterance normaliser (95th pct RMS)."""
    hop = max(1, int(round(sr / fps)))
    n = int(np.ceil(len(a) / hop)) if len(a) else 0
    if n == 0:
        return [], ref
    pad = np.zeros(n * hop, np.float32)
    pad[:len(a)] = a
    r = np.sqrt(np.mean(pad.reshape(n, hop) ** 2, axis=1))
    if ref is None:
        voiced = r[r > 1e-4]
        ref = float(np.percentile(voiced, 95)) if len(voiced) else 1.0
        ref = max(ref, 1e-4)
    v = np.clip(r / ref, 0, 1)
    return [[int(round(i * 1000 / fps)), round(float(x), 3)] for i, x in enumerate(v)], ref


# --------------------------------------------------------------------------- "sultry" chain (numpy only)
# The old polish() chain only ever SUBTRACTED: -3 dB shelf above 9 kHz and up to -6 dB de-ess on top of a
# clone whose decoder already has almost nothing above 4 kHz (0.3 % of the energy vs 1.2 % in Ko's own
# sample), so the reply came out dull, dry and even. sultry() adds back what a close, warm, breathy voice has:
#   proximity warmth (+150 Hz, boxiness cut @280) -> presence (+2.8 kHz) -> air (+6 kHz)  [static EQ, gentler de-ess]
#   breath layer: band-limited noise that follows the voice's own envelope (aspiration, -26 dB under it)
#   soft 2:1 compression above the speech floor (quiet, breathy words stay close and audible)
#   partial loudness match + look-ahead limiter, then a short decaying exhale after the line.
# Cost: one STFT pass + a few vector ops, a few ms per sentence on the i5-8250U; no ffmpeg needed.


def _shaped_noise(n, sr, lo, hi, seed, tilt_db_oct=-3.0):
    """Band-limited, gently tilted noise with unit RMS (FFT-shaped; deterministic per seed)."""
    if n < 8:
        return np.zeros(n, np.float32)
    rng = np.random.default_rng(seed)
    X = np.fft.rfft(rng.standard_normal(n))
    f = np.fft.rfftfreq(n, 1 / sr)
    lo_m = 1 / (1 + (lo / np.maximum(f, 1.0)) ** 4)           # 2nd-order-ish high-pass
    hi_m = 1 / (1 + (np.maximum(f, 1.0) / hi) ** 4)           # and low-pass
    tilt = (np.maximum(f, 1.0) / 1000.0) ** (tilt_db_oct / 6.02)
    y = np.fft.irfft(X * lo_m * hi_m * tilt, n)
    return (y / (np.sqrt(np.mean(y ** 2)) + 1e-9)).astype(np.float32)


def _smooth_env(x, sr, ms=18.0):
    """Short-time RMS envelope per sample (moving average of x^2, sqrt)."""
    k = max(3, int(sr * ms / 1000) | 1)
    e = np.convolve(np.pad(x.astype(np.float64) ** 2, (k // 2, k // 2), mode="edge"), np.ones(k) / k, mode="valid")
    return np.sqrt(np.maximum(e, 0)).astype(np.float32)


def soft_compress(y, sr, ratio=2.0, thresh_db=-26.0, attack_ms=6.0, release_ms=90.0):
    """Feed-forward RMS compressor (threshold re the line's own 95th-percentile level, no makeup: loudness
    matching afterwards lifts the quiet, breathy parts)."""
    if len(y) < 64:
        return y
    env = _smooth_env(y, sr, 12.0)
    ref = np.percentile(env[env > 1e-5], 95) if np.any(env > 1e-5) else 1.0
    db = 20 * np.log10(np.maximum(env, 1e-6) / (ref + 1e-9))
    over = np.maximum(db - thresh_db, 0.0)
    g_db = -over * (1.0 - 1.0 / ratio) * (db > -60)
    # attack/release by smoothing: fast on the way down (g_db falling), slow on the way up
    a, r = max(1, int(attack_ms * sr / 1000)), max(1, int(release_ms * sr / 1000))
    down = g_db
    k_att = np.ones(a) / a
    k_rel = np.ones(r) / r
    fast = np.convolve(np.pad(down, (a // 2, a - 1 - a // 2), mode="edge"), k_att, mode="valid")
    slow = np.convolve(np.pad(down, (r // 2, r - 1 - r // 2), mode="edge"), k_rel, mode="valid")
    g = np.minimum(fast, slow)          # follow the deeper of the two: quick to clamp, slow to let go
    return (y * 10 ** (g / 20)).astype(np.float32)


def phrase_fall(y, sr, fall_st=1.2, ms=450.0, skip_ms=70.0):
    """Sentence-final 'purr': the last ~ms of the line glides down by fall_st semitones (and slows ~3 %),
    like a voice trailing off. One variable-rate resample (np.interp) - no ffmpeg, no extra latency."""
    n = len(y)
    L = int(sr * ms / 1000)
    if fall_st <= 0 or n < L * 2:
        return y
    hold = int(sr * skip_ms / 1000)               # leave the very last 70 ms (decay/silence) alone
    k0 = n - hold - L
    s = np.zeros(n)
    t = np.clip((np.arange(n) - k0) / L, 0.0, 1.0)
    s = t * t * (3 - 2 * t)                       # smoothstep 0..1
    rate = 2.0 ** (-fall_st * s / 12.0)          # input samples consumed per output sample
    pos = np.concatenate([[0.0], np.cumsum(rate)])
    m = int(np.searchsorted(pos, n - 1))
    out = np.interp(pos[:m], np.arange(n), y)
    return out.astype(np.float32)


def sultry(a, sr, lufs=-17.0, true_peak=-1.5, warmth_db=0.5, presence_db=1.5, air_db=0.0, deess_db=2.0,
           breath_db=-100.0, exhale_ms=0.0, exhale_db=-27.0, ratio=2.0, ref_gain_db=None, seed=0, tail=1.0, fall_st=0.0,
           bells=None, shelf=None):
    """Warm/breathy/close 'bedroom' chain for one sentence. Same contract as polish(): returns
    (audio, ref_gain_db). tail scales the exhale after the line (0 = none, e.g. mid-sentence chunk)."""
    a = trim(np.asarray(a, np.float32), sr, thresh_db=-50.0, pre_ms=40.0, post_ms=60.0)
    if not len(a):
        return a, ref_gain_db
    if fall_st > 0 and tail >= 0.99:                # only after a statement (. or ...), not ? / mid-sentence
        a = phrase_fall(a, sr, fall_st)
    if bells is None:   # default sultry tone; a preset can pass its own [[Hz, q, dB], ...] (Carolin match)
        bells = ((150, 0.8, warmth_db), (280, 1.0, -1.5), (2800, 0.9, presence_db), (6200, 0.8, air_db))
    y = eq_deess(a, sr, 80.0, tuple(tuple(b) for b in bells), tuple(shelf) if shelf else None, deess_db,
                 (5500, 10500), 0.40)
    # breath: aspiration noise riding the voice's own envelope (never in the silence between words)
    if breath_db > -59:
        env = _smooth_env(y, sr, 20.0)
        hi = min(7500.0, sr * 0.45)
        y = y + _shaped_noise(len(y), sr, 1400.0, hi, seed + 11) * env * 10 ** (breath_db / 20)
    y = soft_compress(y, sr, ratio)
    if ref_gain_db is None:
        L = loudness(y, sr)
        ref_gain_db = 0.0 if L is None else float(np.clip(lufs - L, -18, 18))
    y = limit(y * 10 ** (ref_gain_db / 20), sr, 10 ** (true_peak / 20))
    if tail > 0 and exhale_ms > 0:
        n = int(sr * exhale_ms / 1000)
        t = np.arange(n) / sr
        shape = np.minimum(1.0, t / 0.045) * np.exp(-t / (exhale_ms / 1000 / 2.6))   # soft in, long decay
        lvl = float(np.percentile(np.abs(y[np.abs(y) > 1e-4]), 90)) if np.any(np.abs(y) > 1e-4) else 0.1
        ex = _shaped_noise(n, sr, 900.0, min(6500.0, sr * 0.42), seed + 29) * shape * lvl * 10 ** (exhale_db / 20) * tail
        # let the last word ring into it: overlap the first 40 ms
        y = np.concatenate([y, np.zeros(n, np.float32)])
        y[len(y) - n:] += ex.astype(np.float32)
    return fade(y, sr, 8.0, 25.0), ref_gain_db



# --------------------------------------------------------------------------- formant-preserving pitch shift (numpy)
# Changes pitch WITHOUT changing the tempo and WITHOUT moving the formants (depth stays). Steps:
#   1. spectral-envelope warp: divide the STFT by its smoothed envelope, resample the envelope along frequency by
#      1/ratio, multiply back (formants stay put)
#   2. resample by 1/ratio (pitch * ratio, duration / ratio), then WSOLA time-stretch by ratio (duration restored)
# Used only when ffmpeg/rubberband is missing (rubberband formant=preserved is preferred when present).


def _smooth_env_spec(mag, width):
    k = np.ones(width) / width
    out = np.empty_like(mag)
    for i in range(mag.shape[0]):
        m = mag[i]
        c = np.convolve(np.pad(m, (width, width), mode="edge"), k, mode="same")[width:-width]
        out[i] = np.convolve(np.pad(c, (width, width), mode="edge"), k, mode="same")[width:-width]
    return out


def _wsola(x, alpha, sr, frame_ms=30.0, hop_ms=10.0, search_ms=8.0):
    """Time-scale by alpha (len(out) = alpha * len(x)), pitch unchanged."""
    N, Hs, tol = int(sr * frame_ms / 1000), int(sr * hop_ms / 1000), int(sr * search_ms / 1000)
    Ha = Hs / alpha
    win = np.hanning(N).astype(np.float32)
    pad = N + tol + 2
    x = np.concatenate([np.asarray(x, np.float32), np.zeros(pad, np.float32)])
    n_out = int(len(x) * alpha)
    out = np.zeros(n_out + N, np.float32)
    wsum = np.zeros(n_out + N, np.float32)
    pos_in, pos_out, prev = 0.0, 0, None
    while pos_out + N < n_out and int(pos_in) + N + tol < len(x):
        c = int(round(pos_in))
        best = c
        if prev is not None:
            lo, hi = max(0, c - tol), min(len(x) - N, c + tol)
            cands = np.arange(lo, hi + 1, 2)
            if len(cands):
                idx = cands[:, None] + np.arange(N)[None, :]
                seg = x[idx]
                score = (seg @ prev) / (np.sqrt((seg * seg).sum(1)) + 1e-9)
                best = int(cands[int(np.argmax(score))])
        out[pos_out:pos_out + N] += x[best:best + N] * win
        wsum[pos_out:pos_out + N] += win
        nxt = best + Hs
        prev = x[nxt:nxt + N] if nxt + N <= len(x) else None
        pos_in += Ha
        pos_out += Hs
    y = out / np.maximum(wsum, 1e-6)
    return y[:int(round((len(x) - pad) * alpha))].astype(np.float32)


def _fft_resample_local(x, n_out):
    n = len(x)
    if n == 0 or n_out == n:
        return x.astype(np.float32)
    X = np.fft.rfft(x)
    m = n_out // 2 + 1
    Y = np.zeros(m, dtype=complex)
    k = min(m, len(X))
    Y[:k] = X[:k]
    return (np.fft.irfft(Y, n_out) * (n_out / n)).astype(np.float32)


def pitch_shift_formant(x, sr, st):
    """Shift pitch by st semitones, formants and duration preserved (numpy only)."""
    x = np.asarray(x, np.float32)
    if abs(st) < 0.05 or len(x) < 2048:
        return x
    r = 2.0 ** (st / 12.0)
    n, hop = 1024, 256
    X, w, n_pad = stft(x, n, hop)
    env = _smooth_env_spec(np.abs(X), 12) + 1e-7
    bins = np.arange(X.shape[1])
    src = bins * r
    warped = np.empty_like(env)
    for i in range(env.shape[0]):
        warped[i] = np.interp(src, bins, env[i])
    y = istft(X * (warped / env), w, n_pad, len(x), n, hop)
    y = _fft_resample_local(y, int(round(len(y) / r)))
    return _wsola(y, r, sr)


def clone_level(a, sr, lufs=-17.0, true_peak=-1.5, ref_gain_db=None):
    """Transparent finishing for a cloned voice: trim, 80 Hz rumble cut, loudness match, limiter, fades.
    No EQ, no pitch move, no added noise: the clone keeps the reference voice's own timbre."""
    a = trim(np.asarray(a, np.float32), sr)
    if not len(a):
        return a, ref_gain_db
    y = eq_deess(a, sr, 80.0, (), None, 0.0)
    if ref_gain_db is None:
        L = loudness(y, sr)
        ref_gain_db = 0.0 if L is None else float(np.clip(lufs - L, -18, 18))
    y = limit(y * 10 ** (ref_gain_db / 20), sr, 10 ** (true_peak / 20))
    return fade(y, sr), ref_gain_db


def shorten_pauses(a, sr, keep_ms=70.0, min_ms=140.0, thr_db=-40.0, xfade_ms=6.0):
    """Make speech faster WITHOUT time-stretching the words: internal pauses (quiet runs longer than min_ms,
    not at the very start/end) are cut down to keep_ms, joined with a short equal-power crossfade.
    Used for Candi: a 1.2x WSOLA stretch on top of the +3.5 st pitch shift smeared consonants."""
    a = np.asarray(a, np.float32)
    hop = max(1, int(sr * 0.01))
    n = len(a) // hop
    if n < 4:
        return a
    env = np.sqrt(np.mean(a[:n * hop].reshape(n, hop) ** 2, axis=1)) + 1e-9
    db = 20 * np.log10(env)
    q = db < db.max() + thr_db
    k = int(sr * keep_ms / 1000)
    cuts = []
    i = 0
    while i < n:
        if q[i]:
            j = i
            while j < n and q[j]:
                j += 1
            s, e = i * hop, min(len(a), j * hop)
            if i > 0 and j < n and (e - s) > sr * min_ms / 1000 and (e - s) - k > 0:
                cuts.append((s + k // 2, e - (k - k // 2)))
            i = j
        else:
            i += 1
    if not cuts:
        return a
    x = int(sr * xfade_ms / 1000)
    out = a
    for s, e in reversed(cuts):
        s = max(x, s)
        e = min(len(out) - x, e)
        if e - s < 2:
            continue
        left, right = out[:s], out[e:]
        m = min(x, len(left), len(right))
        if m >= 2:
            w = np.linspace(0, np.pi / 2, m, dtype=np.float32)
            mid = left[-m:] * np.cos(w) + right[:m] * np.sin(w)
            out = np.concatenate([left[:-m], mid, right[m:]])
        else:
            out = np.concatenate([left, right])
    return out.astype(np.float32)
