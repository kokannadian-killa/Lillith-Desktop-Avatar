package com.kokannadian.lillith;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Pattern;

/**
 * Phone clip creator, the pure part (no Android classes, so it runs in JVM tests):
 * the change recipe, the keyword reading of a typed request, the adults-only check,
 * safe new clip names, frame order / timing, and the user_manifest.toml text that
 * lets the engine load saved clips (filesDir/user-clips, merged add-only at load).
 */
final class ClipCreatorPlan {
    static final int MAX_OUT_FRAMES = 96;
    static final int MAX_SAVED = 40;
    static final int MAX_REQUEST = 200;

    private ClipCreatorPlan() {}

    /** What to do, in order: speed, reverse, ping-pong, zoom, join. */
    static final class Recipe {
        float speed = 1f;       // 0.5 = half speed, 2 = double
        boolean reverse;
        boolean pingPong;
        float zoom = 1f;        // 1 = none, up to 2
        boolean join;           // append the second picked clip
        String request = "";

        Recipe copy() {
            Recipe r = new Recipe();
            r.speed = speed; r.reverse = reverse; r.pingPong = pingPong;
            r.zoom = zoom; r.join = join; r.request = request;
            return r;
        }

        String describe() {
            List<String> p = new ArrayList<>();
            if (speed != 1f) p.add(String.format(Locale.ROOT, "speed x%.2f", speed));
            if (reverse) p.add("reverse");
            if (pingPong) p.add("ping-pong loop");
            if (zoom != 1f) p.add(String.format(Locale.ROOT, "zoom x%.2f", zoom));
            if (join) p.add("join with second clip");
            return p.isEmpty() ? "no change (a copy)" : String.join(", ", p);
        }
    }

    // Same adults-only patterns as the desktop planner (tools/video-pipeline/clip_schema.py).
    private static final Pattern[] MINOR = {
        Pattern.compile("\\b(minor|minors|underage|under[- ]?age|child|children|kid|kids|toddler|infant|baby|babies)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(pre[- ]?teen|preteen|tween|teen|teens|teenage|teenager|teenagers|adolescent|juvenile|pubescent)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(loli|lolita|shota|shotacon|lolicon|cub|jailbait|cp|csam)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(school\\s*girl|school\\s*boy|school\\s*child|middle\\s*school|elementary\\s*school|high\\s*schooler|kindergarten)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(young\\s*girl|young\\s*boy|little\\s*girl|little\\s*boy|young[- ]?looking|child[- ]?like|looks?\\s+young|boyish\\s+child)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b([0-9]|1[0-7])\\s*(?:y/?o|yr\\s*old|yrs?\\s*old|years?\\s*old)\\b", Pattern.CASE_INSENSITIVE),
        Pattern.compile("\\b(?:age|aged)\\s*([0-9]|1[0-7])\\b", Pattern.CASE_INSENSITIVE),
    };

    /** True when the text asks for minors or young-seeming characters. */
    static boolean mentionsMinor(String text) {
        if (text == null) return false;
        String t = text.replace('_', ' ').replace('-', ' ');
        for (Pattern p : MINOR) if (p.matcher(text).find() || p.matcher(t).find()) return true;
        return false;
    }

    /**
     * Reads a short typed request into {@code base} (a copy). Returns null when refused
     * by the adults-only check. Unknown words are ignored.
     */
    static Recipe fromRequest(String request, Recipe base) {
        Recipe r = base.copy();
        if (request == null) return r;
        String q = request.length() > MAX_REQUEST ? request.substring(0, MAX_REQUEST) : request;
        r.request = q;
        if (mentionsMinor(q)) return null;
        String s = q.toLowerCase(Locale.ROOT);
        if (has(s, "slow", "slower", "slowly")) r.speed = 0.5f;
        if (has(s, "fast", "faster", "quick", "quickly", "speed up")) r.speed = 2f;
        if (has(s, "reverse", "reversed", "backward", "backwards", "rewind")) r.reverse = true;
        if (has(s, "ping-pong", "pingpong", "ping pong", "boomerang", "back and forth", "loop")) r.pingPong = true;
        if (has(s, "zoom", "close-up", "close up", "closeup", "closer")) r.zoom = 1.5f;
        if (has(s, "join", "combine", "splice", "then", "followed by", "together")) r.join = true;
        return r;
    }

    private static boolean has(String s, String... words) {
        for (String w : words) {
            int i = s.indexOf(w);
            while (i >= 0) {
                boolean lb = i == 0 || !Character.isLetterOrDigit(s.charAt(i - 1));
                int e = i + w.length();
                boolean rb = e >= s.length() || !Character.isLetterOrDigit(s.charAt(e));
                if (lb && rb) return true;
                i = s.indexOf(w, i + 1);
            }
        }
        return false;
    }

    /** Lower-case a-z 0-9 _ from a clip name, at most 40 chars. */
    static String safeName(String s) {
        StringBuilder b = new StringBuilder();
        boolean us = false;
        for (char c : (s == null ? "" : s).toLowerCase(Locale.ROOT).toCharArray()) {
            if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')) { b.append(c); us = false; }
            else if (!us && b.length() > 0) { b.append('_'); us = true; }
            if (b.length() >= 40) break;
        }
        String out = b.toString();
        while (out.endsWith("_")) out = out.substring(0, out.length() - 1);
        return out.isEmpty() ? "clip" : out;
    }

    /** A new name "made_<base>[_suffix]" that is in none of {@code taken}. Never an existing name. */
    static String newName(String base, java.util.Collection<String> taken) {
        String b = "made_" + safeName(base);
        if (b.length() > 44) b = b.substring(0, 44);
        if (!taken.contains(b)) return b;
        for (int i = 2; i < 10000; i++) {
            String n = b + "_" + i;
            if (!taken.contains(n)) return n;
        }
        throw new IllegalStateException("no free name");
    }

    /** Source frame indexes after speed, reverse, ping-pong (before join). */
    static int[] order(int n, Recipe r) {
        if (n <= 0) return new int[0];
        float sp = r.speed <= 0 ? 1f : Math.max(0.25f, Math.min(4f, r.speed));
        int m = Math.max(1, Math.round(n / sp));
        int[] fwd = new int[m];
        for (int i = 0; i < m; i++) {
            int src = m == 1 ? 0 : (int) Math.round((double) i * (n - 1) / (m - 1));
            fwd[i] = Math.min(n - 1, src);
        }
        if (r.reverse) {
            for (int i = 0, j = m - 1; i < j; i++, j--) { int t = fwd[i]; fwd[i] = fwd[j]; fwd[j] = t; }
        }
        if (!r.pingPong || m < 2) return fwd;
        int[] pp = new int[2 * m - 2];
        System.arraycopy(fwd, 0, pp, 0, m);
        for (int i = 1; i < m - 1; i++) pp[m + i - 1] = fwd[m - 1 - i];
        return pp;
    }

    /** Evenly trims an order down to at most {@code max} frames. */
    static int[] cap(int[] order, int max) {
        if (order.length <= max) return order;
        int[] out = new int[max];
        for (int i = 0; i < max; i++) out[i] = order[(int) ((long) i * order.length / max)];
        return out;
    }

    static boolean validClipName(String n) {
        return n != null && n.matches("[a-z0-9_]{1,64}") && !n.contains("..");
    }

    /** One saved clip's manifest entry. Page is absolute so it resolves from any manifest folder. */
    static String manifestEntry(String name, String absSheet, int frames, int w, int h, float fps,
                                Integer baseline, int[] durationsMs, int severity, String tags) {
        StringBuilder b = new StringBuilder();
        b.append("\n[clips.").append(name).append("]\n");
        b.append("page = \"").append(absSheet.replace("\\", "\\\\").replace("\"", "\\\"")).append("\"\n");
        b.append(String.format(Locale.ROOT, "fps = %.3f\n", fps > 0 ? fps : 12f));
        b.append("mode = \"loop\"\n");
        if (baseline != null) b.append("baseline_y = ").append(baseline).append('\n');
        b.append("severity = ").append(Math.max(0, Math.min(5, severity))).append('\n');
        if (tags != null && tags.startsWith("[") && tags.endsWith("]") && !tags.contains("\n"))
            b.append("tags = ").append(tags).append('\n');
        else
            b.append("tags = [\"user\", \"made_on_phone\"]\n");
        int ax = w / 2, ay = baseline != null ? baseline : h - 8;
        for (int i = 0; i < frames; i++) {
            b.append("\n[[clips.").append(name).append(".frames]]\n");
            b.append("x = ").append(i * w).append("\ny = 0\nw = ").append(w).append("\nh = ").append(h).append('\n');
            b.append("anchor = [").append(ax).append(", ").append(ay).append("]\n");
        }
        if (durationsMs != null && durationsMs.length == frames) {
            b.append("\nframe_durations_note = \"per-frame timing kept from the source\"\n");
        }
        return b.toString();
    }
}
