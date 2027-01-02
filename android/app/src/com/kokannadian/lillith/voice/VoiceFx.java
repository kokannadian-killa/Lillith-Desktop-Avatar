package com.kokannadian.lillith.voice;

/**
 * Tempo and pitch for the cloned voices, ported from the desktop kit:
 * dsp._wsola (time-scale, pitch kept) and dsp.pitch_shift_formant (pitch by semitones, formants and
 * duration kept). The default "lillith" preset (Candi) uses speed 1.2 and pitch +3.5.
 */
public final class VoiceFx {
    private VoiceFx() {}

    /** dsp._wsola: len(out) = alpha * len(x); alpha < 1 = faster. */
    public static float[] wsola(float[] in, double alpha, int sr) {
        if (in.length == 0 || Math.abs(alpha - 1) < 1e-3) return in;
        final int N = (int) (sr * 30.0 / 1000), Hs = (int) (sr * 10.0 / 1000), tol = (int) (sr * 8.0 / 1000);
        final double Ha = Hs / alpha;
        float[] win = new float[N];
        for (int i = 0; i < N; i++) win[i] = (float) (0.5 - 0.5 * Math.cos(2 * Math.PI * i / (N - 1)));
        int pad = N + tol + 2;
        float[] x = new float[in.length + pad];
        System.arraycopy(in, 0, x, 0, in.length);
        int nOut = (int) (x.length * alpha);
        double[] out = new double[nOut + N], wsum = new double[nOut + N];
        double posIn = 0;
        int posOut = 0;
        boolean havePrev = false;
        int prevStart = 0;
        while (posOut + N < nOut && (int) posIn + N + tol < x.length) {
            int c = (int) Math.round(posIn);
            int best = c;
            if (havePrev) {
                int lo = Math.max(0, c - tol), hi = Math.min(x.length - N, c + tol);
                double bestScore = Double.NEGATIVE_INFINITY;
                for (int cand = lo; cand <= hi; cand += 2) {
                    double dot = 0, ss = 0;
                    for (int i = 0; i < N; i++) {
                        double v = x[cand + i];
                        dot += v * x[prevStart + i];
                        ss += v * v;
                    }
                    double score = dot / (Math.sqrt(ss) + 1e-9);
                    if (score > bestScore) {
                        bestScore = score;
                        best = cand;
                    }
                }
            }
            for (int i = 0; i < N; i++) {
                out[posOut + i] += x[best + i] * win[i];
                wsum[posOut + i] += win[i];
            }
            int nxt = best + Hs;
            havePrev = nxt + N <= x.length;
            prevStart = nxt;
            posIn += Ha;
            posOut += Hs;
        }
        int len = (int) Math.round((x.length - pad) * alpha);
        float[] y = new float[Math.max(0, Math.min(len, out.length))];
        for (int i = 0; i < y.length; i++) y[i] = (float) (out[i] / Math.max(wsum[i], 1e-6));
        return y;
    }

    /** FFT resample (core._fft_resample): length n to nOut. */
    static float[] fftResample(float[] x, int nOut) {
        int n = x.length;
        if (n == 0 || nOut == n) return x;
        if (nOut <= 0) return new float[0];
        double[] re = new double[n], im = new double[n];
        for (int i = 0; i < n; i++) re[i] = x[i];
        Dsp.Fft.of(n).transform(re, im, false);
        // numpy irfft(Y, n_out): spectrum truncated or zero-padded to n_out/2+1 bins
        int m = nOut / 2 + 1;
        double[] yr = new double[m], yi = new double[m];
        int k = Math.min(m, n / 2 + 1);
        System.arraycopy(re, 0, yr, 0, k);
        System.arraycopy(im, 0, yi, 0, k);
        if (n % 2 == 0 && nOut > n) {
            // bin n/2 was the Nyquist bin of an even-length input: numpy treats it as a full bin when the output is longer
        }
        double[] fr = new double[nOut], fi = new double[nOut];
        for (int j = 0; j < nOut; j++) {
            if (j < m) {
                fr[j] = yr[j];
                fi[j] = yi[j];
            } else {
                fr[j] = yr[nOut - j];
                fi[j] = -yi[nOut - j];
            }
        }
        // numpy irfft for even n_out halves the Nyquist bin? numpy's irfft expects the last bin to be the Nyquist
        // and treats it as real; Hermitian mirroring above duplicates it correctly only if it is real.
        fi[0] = 0;
        if (nOut % 2 == 0) fi[nOut / 2] = 0;
        // even-length input, longer output: numpy keeps X[n/2] as the last input bin, which lands at index n/2, not Nyquist.
        if (n % 2 == 0 && nOut > n) {
            int h = n / 2;
            // undo: we copied k bins including X[h] into yr[h]; in the output spectrum that bin is not mirrored specially.
        }
        Dsp.Fft.of(nOut).transform(fr, fi, true);
        float[] y = new float[nOut];
        double scale = (double) nOut / n / nOut;
        for (int i = 0; i < nOut; i++) y[i] = (float) (fr[i] * scale);
        return y;
    }

    /** dsp.pitch_shift_formant: shift pitch by st semitones, formants and duration preserved. */
    public static float[] pitchShiftFormant(float[] x, int sr, double st) {
        if (Math.abs(st) < 0.05 || x.length < 2048) return x;
        double r = Math.pow(2.0, st / 12.0);
        final int n = 1024, hop = 256, nb = n / 2 + 1;
        float[] w = new float[n];
        for (int i = 0; i < n; i++) w[i] = (float) (0.5 - 0.5 * Math.cos(2 * Math.PI * i / (n - 1)));
        int nPad = x.length + 2 * n;
        float[] pad = new float[nPad];
        System.arraycopy(x, 0, pad, n, x.length);
        int frames = 1 + (nPad - n) / hop;
        Dsp.Fft fft = Dsp.Fft.of(n);
        double[] fr = new double[n], fi = new double[n];
        double[][] re = new double[frames][nb], im = new double[frames][nb];
        double[][] mag = new double[frames][nb];
        for (int t = 0; t < frames; t++) {
            for (int i = 0; i < n; i++) {
                fr[i] = (float) (pad[t * hop + i] * w[i]);
                fi[i] = 0;
            }
            fft.transform(fr, fi, false);
            for (int k = 0; k < nb; k++) {
                re[t][k] = fr[k];
                im[t][k] = fi[k];
                mag[t][k] = Math.hypot(fr[k], fi[k]);
            }
        }
        double[] out = new double[nPad], norm = new double[nPad];
        for (int t = 0; t < frames; t++) {
            double[] env = smooth(mag[t], 12);
            for (int k = 0; k < nb; k++) env[k] += 1e-7;
            for (int k = 0; k < nb; k++) {
                double src = k * r;
                double warped;
                if (src >= nb - 1) warped = env[nb - 1];
                else {
                    int i0 = (int) Math.floor(src);
                    double fpart = src - i0;
                    warped = env[i0] * (1 - fpart) + env[i0 + 1] * fpart;
                }
                double g = warped / env[k];
                re[t][k] *= g;
                im[t][k] *= g;
            }
            irfft(fft, re[t], im[t], n, fr, fi);
            int o = t * hop;
            for (int i = 0; i < n; i++) {
                out[o + i] += fr[i] * w[i];
                norm[o + i] += (double) w[i] * w[i];
            }
        }
        float[] y = new float[x.length];
        for (int i = 0; i < x.length; i++) y[i] = (float) (out[n + i] / Math.max(norm[n + i], 1e-6));
        y = fftResample(y, (int) Math.round(y.length / r));
        return wsola(y, r, sr);
    }

    /** dsp._smooth_env_spec: two moving averages of `width`, edge padded. */
    private static double[] smooth(double[] m, int width) {
        return movavg(movavg(m, width), width);
    }

    private static double[] movavg(double[] m, int width) {
        int n = m.length;
        double[] p = new double[n + 2 * width];
        for (int i = 0; i < width; i++) {
            p[i] = m[0];
            p[n + width + i] = m[n - 1];
        }
        System.arraycopy(m, 0, p, width, n);
        // np.convolve(padded, ones/width, 'same') then [width:-width]
        int klen = width;
        int full = p.length + klen - 1;
        double[] same = new double[p.length];
        int start = (full - p.length) / 2; // 'same' offset
        for (int i = 0; i < p.length; i++) {
            double s = 0;
            for (int k = 0; k < klen; k++) {
                int j = i + start - k + (klen - 1);
                // convolution index: out[i] = sum_k p[i + start - k]? compute directly
            }
            same[i] = s;
        }
        // simpler direct 'same' convolution
        int off = (klen - 1) / 2;
        for (int i = 0; i < p.length; i++) {
            double s = 0;
            for (int k = 0; k < klen; k++) {
                int j = i + off - k;
                if (j >= 0 && j < p.length) s += p[j];
            }
            same[i] = s / klen;
        }
        double[] o = new double[n];
        System.arraycopy(same, width, o, 0, n);
        return o;
    }

    private static void irfft(Dsp.Fft fft, double[] re, double[] im, int n, double[] fr, double[] fi) {
        int nb = n / 2 + 1;
        for (int k = 0; k < n; k++) {
            if (k < nb) {
                fr[k] = re[k];
                fi[k] = im[k];
            } else {
                fr[k] = re[n - k];
                fi[k] = -im[n - k];
            }
        }
        fi[0] = 0;
        if (n % 2 == 0) fi[n / 2] = 0;
        fft.transform(fr, fi, true);
        for (int i = 0; i < n; i++) fr[i] /= n;
    }

    /**
     * dsp.shorten_pauses: internal pauses (quiet 10 ms frames more than 40 dB under the loudest, runs longer than
     * 140 ms, not at the very start/end) are cut down to 70 ms with a 6 ms equal-power crossfade. Speech gets faster
     * without time-stretching the words.
     */
    public static float[] shortenPauses(float[] a, int sr) {
        return shortenPauses(a, sr, 70.0, 140.0, -40.0, 6.0);
    }

    public static float[] shortenPauses(float[] a, int sr, double keepMs, double minMs, double thrDb, double xfadeMs) {
        final int hop = Math.max(1, (int) (sr * 0.01));
        final int n = a.length / hop;
        if (n < 4) return a;
        double[] db = new double[n];
        double mx = -1e9;
        for (int f = 0; f < n; f++) {
            double s = 0;
            for (int i = 0; i < hop; i++) { double v = a[f * hop + i]; s += v * v; }
            db[f] = 20 * Math.log10(Math.sqrt(s / hop) + 1e-9);
            mx = Math.max(mx, db[f]);
        }
        final int k = (int) (sr * keepMs / 1000);
        java.util.List<int[]> cuts = new java.util.ArrayList<>();
        int i = 0;
        while (i < n) {
            if (db[i] < mx + thrDb) {
                int j = i;
                while (j < n && db[j] < mx + thrDb) j++;
                int s = i * hop, e = Math.min(a.length, j * hop);
                if (i > 0 && j < n && (e - s) > sr * minMs / 1000 && (e - s) - k > 0)
                    cuts.add(new int[] {s + k / 2, e - (k - k / 2)});
                i = j;
            } else i++;
        }
        if (cuts.isEmpty()) return a;
        final int x = (int) (sr * xfadeMs / 1000);
        float[] out = a;
        for (int c = cuts.size() - 1; c >= 0; c--) {
            int s = Math.max(x, cuts.get(c)[0]);
            int e = Math.min(out.length - x, cuts.get(c)[1]);
            if (e - s < 2) continue;
            int ll = s, rl = out.length - e;
            int m = Math.min(x, Math.min(ll, rl));
            float[] nw;
            if (m >= 2) {
                nw = new float[ll - m + m + rl - m];
                System.arraycopy(out, 0, nw, 0, ll - m);
                for (int q = 0; q < m; q++) {
                    double w = Math.PI / 2 * q / (m - 1);
                    nw[ll - m + q] = (float) (out[ll - m + q] * Math.cos(w) + out[e + q] * Math.sin(w));
                }
                System.arraycopy(out, e + m, nw, ll, rl - m);
            } else {
                nw = new float[ll + rl];
                System.arraycopy(out, 0, nw, 0, ll);
                System.arraycopy(out, e, nw, ll, rl);
            }
            out = nw;
        }
        return out;
    }
}
