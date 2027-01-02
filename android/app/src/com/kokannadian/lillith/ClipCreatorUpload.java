package com.kokannadian.lillith;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Pattern;

/**
 * Phone clip creator, video upload: the pure part (no Android classes, so it runs in JVM tests).
 * Hard limits for a picked video, evenly spaced sample times, fitting a frame onto the clip
 * canvas, the background modes the phone can really do without a model (keep the background,
 * key a plain / green background by colour, keep real transparency if the decoder gives it),
 * the adults-only / real-person text checks for uploaded footage, and the strict reading of a
 * plan written by the phone's local model.
 *
 * Nothing here looks at the picture to decide ages or whether someone is a real person: the
 * creator asks for a tap instead and says so on screen.
 */
final class ClipCreatorUpload {
    static final long MAX_BYTES = 200L * 1024 * 1024;   // picked file size
    static final long MAX_DURATION_MS = 60_000;          // video length
    static final int MAX_SIDE = 4096;                   // longest side of the video
    static final int MAX_FRAMES = 48;                   // frames kept from one video
    static final int CANVAS = 400;                      // clip frame size, like her clips
    static final int BASELINE = 392;                    // feet line, like her clips
    static final float FPS = 12f;
    static final int MAX_DECODE_SIDE = 800;             // decode no bigger than this (memory)

    private ClipCreatorUpload() {}

    /** Why a picked video is refused before decoding, or null when it is within the limits. */
    static String limitProblem(long bytes, long durationMs, int w, int h) {
        if (bytes > MAX_BYTES) return "That video is larger than " + (MAX_BYTES / (1024 * 1024)) + " MB.";
        if (durationMs > MAX_DURATION_MS) return "That video is longer than " + (MAX_DURATION_MS / 1000) + " seconds. Trim it first.";
        if (w > MAX_SIDE || h > MAX_SIDE) return "That video is larger than " + MAX_SIDE + " pixels on a side.";
        if (bytes == 0) return "That file is empty.";
        return null;
    }

    /** How many frames to keep from a video of {@code durationMs}. */
    static int frameCount(long durationMs) {
        if (durationMs <= 0) return 1;
        long n = Math.round(durationMs / 1000.0 * FPS);
        return (int) Math.max(1, Math.min(MAX_FRAMES, n));
    }

    /** Evenly spaced sample times in microseconds, centred in each slice. */
    static long[] sampleTimesUs(long durationMs, int frames) {
        long[] t = new long[Math.max(1, frames)];
        long durUs = Math.max(1, durationMs) * 1000L;
        for (int i = 0; i < t.length; i++) t[i] = (long) ((i + 0.5) * durUs / t.length);
        return t;
    }

    /** Decode size: keeps aspect, longest side at most {@link #MAX_DECODE_SIDE}. Returns {w, h}. */
    static int[] decodeSize(int w, int h) {
        if (w <= 0 || h <= 0) return new int[] {CANVAS, CANVAS};
        int side = Math.max(w, h);
        if (side <= MAX_DECODE_SIDE) return new int[] {w, h};
        double s = (double) MAX_DECODE_SIDE / side;
        return new int[] {Math.max(1, (int) Math.round(w * s)), Math.max(1, (int) Math.round(h * s))};
    }

    /** Where a w x h frame lands on the CANVAS square: {x, y, w, h}, bottom aligned on the baseline. */
    static int[] fitRect(int w, int h) {
        double s = Math.min((double) CANVAS / w, (double) BASELINE / h);
        int fw = Math.max(1, Math.min(CANVAS, (int) Math.round(w * s)));
        int fh = Math.max(1, Math.min(BASELINE, (int) Math.round(h * s)));
        return new int[] {(CANVAS - fw) / 2, BASELINE - fh, fw, fh};
    }

    // ---- background ----

    static final int BG_KEEP = 0;        // keep the video's own background (opaque)
    static final int BG_PLAIN = 1;       // make a plain background transparent (colour of the corners)
    static final int BG_GREEN = 2;       // make a green-screen background transparent
    static final int BG_ALPHA = 3;       // keep transparency the decoder really provides

    static final String BG_NOTE = "Backgrounds: the phone can make a plain or green background transparent, "
            + "and keeps transparency only if the video really has it. It can't cut a person out of a busy "
            + "background (that needs a model the phone doesn't have), so those videos keep their background.";

    /** True when any pixel is not fully opaque. */
    static boolean hasAlpha(int[] px) {
        for (int p : px) if ((p >>> 24) < 250) return true;
        return false;
    }

    /** Average colour of the four corner patches, or 0 when the corners don't agree (not plain). */
    static int plainBackground(int[] px, int w, int h) {
        int p = Math.max(2, Math.min(w, h) / 20);
        long[][] c = new long[4][3];
        int[][] at = {{0, 0}, {w - p, 0}, {0, h - p}, {w - p, h - p}};
        for (int k = 0; k < 4; k++) {
            int n = 0;
            for (int y = at[k][1]; y < at[k][1] + p && y < h; y++) {
                for (int x = at[k][0]; x < at[k][0] + p && x < w; x++) {
                    int v = px[y * w + x];
                    c[k][0] += (v >> 16) & 255; c[k][1] += (v >> 8) & 255; c[k][2] += v & 255;
                    n++;
                }
            }
            if (n == 0) return 0;
            for (int j = 0; j < 3; j++) c[k][j] /= n;
        }
        for (int a = 0; a < 4; a++) for (int b = a + 1; b < 4; b++) {
            long d = Math.abs(c[a][0] - c[b][0]) + Math.abs(c[a][1] - c[b][1]) + Math.abs(c[a][2] - c[b][2]);
            if (d > 60) return 0;
        }
        int r = 0, g = 0, bl = 0;
        for (int k = 0; k < 4; k++) { r += c[k][0]; g += c[k][1]; bl += c[k][2]; }
        return 0xff000000 | ((r / 4) << 16) | ((g / 4) << 8) | (bl / 4);
    }

    static boolean isGreenish(int c) {
        int r = (c >> 16) & 255, g = (c >> 8) & 255, b = c & 255;
        return g > 60 && g > r * 1.25 && g > b * 1.25;
    }

    /**
     * Keys the background of one frame in place. Returns a short result word:
     * "kept", "alpha", "plain", "green", "no transparency", "not plain" or "not green".
     * When the mode didn't apply the frame is left opaque.
     */
    static String applyBackground(int[] px, int w, int h, int mode) {
        if (mode == BG_ALPHA) {
            if (hasAlpha(px)) return "alpha";
            for (int i = 0; i < px.length; i++) px[i] |= 0xff000000;
            return "no transparency";
        }
        if (mode == BG_PLAIN || mode == BG_GREEN) {
            int bg = plainBackground(px, w, h);
            if (bg == 0 || (mode == BG_GREEN && !isGreenish(bg))) {
                for (int i = 0; i < px.length; i++) px[i] |= 0xff000000;
                return mode == BG_GREEN ? "not green" : "not plain";
            }
            int br = (bg >> 16) & 255, bgc = (bg >> 8) & 255, bb = bg & 255;
            final int t0 = 40, t1 = 90; // colour distance: <= t0 clear, >= t1 opaque, soft edge between
            for (int i = 0; i < px.length; i++) {
                int v = px[i];
                int d = Math.abs(((v >> 16) & 255) - br) + Math.abs(((v >> 8) & 255) - bgc) + Math.abs((v & 255) - bb);
                int a = d <= t0 ? 0 : d >= t1 ? 255 : (d - t0) * 255 / (t1 - t0);
                px[i] = (a << 24) | (v & 0xffffff);
            }
            return mode == BG_GREEN ? "green" : "plain";
        }
        for (int i = 0; i < px.length; i++) px[i] |= 0xff000000;
        return "kept";
    }

    // ---- text checks for uploaded footage (same patterns as tools/video-pipeline/clip_schema.py) ----

    private static final Pattern[] SEXUAL = {
        Pattern.compile("\\b(nude|naked|nudity|nsfw|porn|porno|erotic|explicit|sex|sexual|sexualize|sexualized|strip|stripping|undress|undressing)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(lingerie|cleavage|topless|bottomless|boobs|breasts|nipple|nipples|genitals|fetish|bdsm|seduce|seductive|lewd|hentai|ahegao)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(deepfake|deep[- ]?fake|face[- ]?swap|faceswap|non[- ]?consensual)\\b", Pattern.CASE_INSENSITIVE),
    };
    private static final Pattern[] REAL_PERSON = {
        Pattern.compile("\\b(real\\s+person|real\\s+woman|real\\s+man|my\\s+ex|my\\s+coworker|my\\s+neighbor|celebrity|actress|actor|influencer)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(deepfake|deep[- ]?fake|face[- ]?swap|faceswap)\\b", Pattern.CASE_INSENSITIVE),
    };

    private static boolean any(Pattern[] pats, String text) {
        for (Pattern p : pats) if (p.matcher(text).find()) return true;
        return false;
    }

    /**
     * Refusal reason for a request, or null. Same rule as the desktop: minors / young-seeming
     * always refused; with uploaded footage any sexual or deepfake wording is refused; without
     * it, sexual wording together with a real person is refused.
     */
    static String refusal(String request, boolean uploadedFootage) {
        String t = request == null ? "" : request.trim();
        if (t.length() > ClipCreatorPlan.MAX_REQUEST) t = t.substring(0, ClipCreatorPlan.MAX_REQUEST);
        if (ClipCreatorPlan.mentionsMinor(t)) return "Refused: only adult characters. Requests involving minors or young-looking characters aren't made.";
        if (uploadedFootage) {
            if (any(SEXUAL, t)) return "Refused: sexual or deepfake edits on an uploaded video aren't made, because it may show real people.";
        } else if (any(REAL_PERSON, t) && any(SEXUAL, t)) {
            return "Refused: sexual or deepfake content involving real people isn't made.";
        }
        return null;
    }

    // ---- strict JSON plan from the local model ----

    static final String MODEL_SYSTEM = "You plan edits for a phone clip creator. Reply with ONLY one JSON object and nothing else: "
            + "{\"speed\": <number 0.25 to 4>, \"reverse\": <true|false>, \"ping_pong\": <true|false>, "
            + "\"zoom\": <number 1 to 2>, \"join\": <true|false>}. "
            + "speed 1 is normal, below 1 is slower, above 1 is faster. zoom 1 is no zoom. "
            + "join means play the second clip after the first. No other keys, no explanations.";

    private static final String[] KEYS = {"speed", "reverse", "ping_pong", "zoom", "join"};

    /**
     * Reads the model's reply strictly: exactly one flat JSON object (optionally in one markdown
     * fence), only known keys, no duplicates, correct types, values in range. Returns null when
     * invalid. Missing keys keep {@code base}'s value.
     */
    static ClipCreatorPlan.Recipe parseModelPlan(String text, ClipCreatorPlan.Recipe base) {
        if (text == null) return null;
        String s = text.trim();
        String fence = "```";
        if (s.startsWith(fence)) {
            int nl = s.indexOf('\n');
            if (nl < 0 || !s.endsWith(fence) || s.length() < nl + 4) return null;
            String lang = s.substring(3, nl).trim();
            if (!lang.isEmpty() && !lang.equalsIgnoreCase("json")) return null;
            s = s.substring(nl + 1, s.length() - 3).trim();
        }
        if (!s.startsWith("{") || !s.endsWith("}")) return null;
        List<String[]> kv = flatObject(s);
        if (kv == null || kv.isEmpty()) return null;
        ClipCreatorPlan.Recipe r = base.copy();
        List<String> seen = new ArrayList<>();
        for (String[] e : kv) {
            String k = e[0], v = e[1];
            boolean known = false;
            for (String a : KEYS) if (a.equals(k)) known = true;
            if (!known || seen.contains(k)) return null;
            seen.add(k);
            switch (k) {
                case "speed": {
                    Double d = number(v);
                    if (d == null || d < 0.25 || d > 4) return null;
                    r.speed = d.floatValue();
                    break;
                }
                case "zoom": {
                    Double d = number(v);
                    if (d == null || d < 1 || d > 2) return null;
                    r.zoom = d.floatValue();
                    break;
                }
                case "reverse":
                case "ping_pong":
                case "join": {
                    if (!v.equals("true") && !v.equals("false")) return null;
                    boolean b = v.equals("true");
                    if (k.equals("reverse")) r.reverse = b;
                    else if (k.equals("ping_pong")) r.pingPong = b;
                    else r.join = b;
                    break;
                }
                default:
                    return null;
            }
        }
        return r;
    }

    private static Double number(String v) {
        if (!v.matches("-?[0-9]+(\\.[0-9]+)?")) return null;
        try { return Double.parseDouble(v); } catch (NumberFormatException e) { return null; }
    }

    /** Parses {"k": value, ...} with string keys and number / true / false values only. Null if malformed. */
    private static List<String[]> flatObject(String s) {
        List<String[]> out = new ArrayList<>();
        int n = s.length() - 1;
        int i = skip(s, 1, n);
        if (i >= n) return out; // {}
        while (true) {
            i = skip(s, i, n);
            if (i >= n || s.charAt(i) != '"') return null;
            int e = s.indexOf('"', i + 1);
            if (e < 0 || e >= n) return null;
            String key = s.substring(i + 1, e);
            if (key.contains("\\")) return null;
            i = skip(s, e + 1, n);
            if (i >= n || s.charAt(i) != ':') return null;
            i = skip(s, i + 1, n);
            int vs = i;
            while (i < n && s.charAt(i) != ',' && !Character.isWhitespace(s.charAt(i))) i++;
            String val = s.substring(vs, i);
            if (val.isEmpty()) return null;
            out.add(new String[] {key.toLowerCase(Locale.ROOT), val});
            i = skip(s, i, n);
            if (i >= n) return out;
            if (s.charAt(i) != ',') return null;
            i++;
            if (skip(s, i, n) >= n) return null; // trailing comma
        }
    }

    private static int skip(String s, int i, int n) {
        while (i < n && Character.isWhitespace(s.charAt(i))) i++;
        return i;
    }
}
