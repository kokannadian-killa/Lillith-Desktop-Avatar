package com.kokannadian.lillith.voice;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.TreeMap;

/**
 * The desktop kit's sound clips (voices/refs/sfx_&lt;kind&gt;_&lt;n&gt;.s16le), packed for Android as IMA ADPCM
 * (android/sfx-encode.py) and installed under filesDir/voice/sfx/. Same size limits as sounds.clips():
 * short sounds up to 10 s, scenes up to 60 s. A kind's takes rotate, never the same one twice running.
 */
public final class SoundBank {
    private static final int[] STEP = {7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80,
        88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598,
        658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327,
        3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289,
        16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767};
    private static final int[] INDEX = {-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8};

    private final Map<String, List<File>> files = new TreeMap<>();
    private final Map<String, float[]> cache = new HashMap<>();
    private final Map<String, Integer> last = new HashMap<>();
    private final Random rnd;

    public SoundBank(File dir, Random rnd) {
        this.rnd = rnd == null ? new Random() : rnd;
        File[] ls = dir == null ? null : dir.listFiles();
        if (ls == null) return;
        Arrays.sort(ls);
        for (File f : ls) {
            String n = f.getName();
            if (!n.startsWith("sfx_") || !n.endsWith(".adpcm")) continue;
            String[] parts = n.substring(4, n.length() - 6).split("_");
            if (parts.length != 2) continue;
            String k = parts[0];
            boolean scene = VoiceSounds.isScene(k);
            if (!scene && !Arrays.asList(VoiceSounds.KINDS).contains(k)) continue;
            long bytes = f.length();
            long samples = Math.max(0, bytes - 16) * 2;
            long max = scene ? 2_880_000 / 2 : 480_000 / 2;
            if (samples <= 0 || samples > max) continue;
            List<File> l = files.get(k);
            if (l == null) files.put(k, l = new ArrayList<>());
            l.add(f);
        }
    }

    public boolean hasClips() {
        return !files.isEmpty();
    }

    public int takes(String kind) {
        List<File> l = files.get(kind);
        return l == null ? 0 : l.size();
    }

    /** Index of the take picked next for {@code kind} (never the previous one when there are 2+). */
    synchronized int pickIndex(String kind) {
        int n = takes(kind);
        if (n == 0) return -1;
        Integer prev = last.get(kind);
        int i;
        if (n == 1 || prev == null) {
            i = rnd.nextInt(n);
        } else {
            i = rnd.nextInt(n - 1);
            if (i >= prev) i++;
        }
        last.put(kind, i);
        return i;
    }

    /** A clip of {@code kind}, 24 kHz float, or null. */
    public float[] pick(String kind) {
        int i = pickIndex(kind);
        if (i < 0) return null;
        File f = files.get(kind).get(i);
        synchronized (cache) {
            float[] c = cache.get(f.getName());
            if (c != null) return c;
        }
        try {
            float[] c = decode(Files.readAllBytes(f.toPath()));
            // scenes are long: keep only the short sounds decoded
            if (!VoiceSounds.isScene(kind)) {
                synchronized (cache) {
                    cache.put(f.getName(), c);
                }
            }
            return c;
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    /** Decode an LADP file (see android/sfx-encode.py). */
    public static float[] decode(byte[] b) throws IOException {
        if (b.length < 16 || b[0] != 'L' || b[1] != 'A' || b[2] != 'D' || b[3] != 'P') throw new IOException("not LADP");
        int count = (b[8] & 255) | (b[9] & 255) << 8 | (b[10] & 255) << 16 | (b[11] & 255) << 24;
        int pred = (short) ((b[12] & 255) | (b[13] & 255) << 8);
        int index = b.length > 14 ? 0 : 0;
        float[] out = new float[Math.max(0, count)];
        if (count <= 0) return out;
        out[0] = pred / 32768f;
        for (int j = 1; j < count; j++) {
            int bi = 16 + (j - 1) / 2;
            if (bi >= b.length) break;
            int code = ((j - 1) % 2 == 0) ? (b[bi] & 15) : ((b[bi] >> 4) & 15);
            int step = STEP[index];
            int d = step >> 3;
            if ((code & 4) != 0) d += step;
            if ((code & 2) != 0) d += step >> 1;
            if ((code & 1) != 0) d += step >> 2;
            pred = (code & 8) != 0 ? pred - d : pred + d;
            pred = Math.max(-32768, Math.min(32767, pred));
            index = Math.max(0, Math.min(88, index + INDEX[code]));
            out[j] = pred / 32768f;
        }
        return out;
    }
}
