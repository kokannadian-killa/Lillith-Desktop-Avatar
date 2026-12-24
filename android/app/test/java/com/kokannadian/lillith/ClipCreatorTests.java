package com.kokannadian.lillith;

import java.util.Arrays;
import java.util.HashSet;

/** JVM tests for the phone clip creator's pure logic (no Android classes). */
public final class ClipCreatorTests {
    private static int fails = 0, checks = 0;

    static void ok(String what, boolean cond) {
        checks++;
        if (!cond) { fails++; System.out.println("FAIL " + what); }
    }

    static void eq(String what, Object want, Object got) {
        checks++;
        if (!want.equals(got)) { fails++; System.out.println("FAIL " + what + ": want " + want + " got " + got); }
    }

    public static void main(String[] a) {
        ClipCreatorPlan.Recipe base = new ClipCreatorPlan.Recipe();

        // Keywords
        ClipCreatorPlan.Recipe r = ClipCreatorPlan.fromRequest("slow ping-pong loop with zoom", base);
        ok("slow", r.speed == 0.5f);
        ok("pingpong", r.pingPong);
        ok("zoom", r.zoom == 1.5f);
        r = ClipCreatorPlan.fromRequest("faster and reversed, then join", base);
        ok("fast", r.speed == 2f);
        ok("reverse", r.reverse);
        ok("join", r.join);
        r = ClipCreatorPlan.fromRequest("something else entirely", base);
        ok("no change", r.describe().equals("no change (a copy)"));
        r = ClipCreatorPlan.fromRequest("looping", base);
        ok("word boundary: looping is not loop", !r.pingPong);

        // Adults-only limit in code
        for (String bad : new String[] {"slow loop of a child", "teen dance", "loli zoom", "schoolgirl wave",
                "young girl kissing", "12 years old", "aged 15", "little_girl", "preteen"}) {
            ok("refused: " + bad, ClipCreatorPlan.fromRequest(bad, base) == null);
            ok("mentionsMinor: " + bad, ClipCreatorPlan.mentionsMinor(bad));
        }
        for (String good : new String[] {"slow seductive strip tease", "nude zoom loop", "reverse blow kiss", "eighteen"}) {
            ok("adult allowed: " + good, ClipCreatorPlan.fromRequest(good, base) != null);
        }

        // Frame order
        ClipCreatorPlan.Recipe s = new ClipCreatorPlan.Recipe();
        eq("normal order", "[0, 1, 2, 3]", Arrays.toString(ClipCreatorPlan.order(4, s)));
        s.reverse = true;
        eq("reverse order", "[3, 2, 1, 0]", Arrays.toString(ClipCreatorPlan.order(4, s)));
        s.reverse = false; s.pingPong = true;
        eq("ping-pong order", "[0, 1, 2, 3, 2, 1]", Arrays.toString(ClipCreatorPlan.order(4, s)));
        s.pingPong = false; s.speed = 0.5f;
        eq("slow doubles frames", 8, ClipCreatorPlan.order(4, s).length);
        s.speed = 2f;
        eq("fast halves frames", 2, ClipCreatorPlan.order(4, s).length);
        eq("single frame", "[0]", Arrays.toString(ClipCreatorPlan.order(1, s)));
        int[] big = new int[200];
        for (int i = 0; i < 200; i++) big[i] = i;
        eq("cap", ClipCreatorPlan.MAX_OUT_FRAMES, ClipCreatorPlan.cap(big, ClipCreatorPlan.MAX_OUT_FRAMES).length);

        // Safe names, never an existing one
        eq("safe", "blow_kiss_2", ClipCreatorPlan.safeName("../../Blow Kiss 2!"));
        eq("safe empty", "clip", ClipCreatorPlan.safeName("../"));
        HashSet<String> taken = new HashSet<>(Arrays.asList("blow_kiss", "made_blow_kiss"));
        eq("new name avoids taken", "made_blow_kiss_2", ClipCreatorPlan.newName("blow_kiss", taken));
        ok("valid name", ClipCreatorPlan.validClipName("made_blow_kiss_2"));
        ok("reject traversal", !ClipCreatorPlan.validClipName("../x"));
        ok("reject slash", !ClipCreatorPlan.validClipName("a/b"));
        ok("reject dotdot", !ClipCreatorPlan.validClipName("a..b"));

        // Manifest entry
        String m = ClipCreatorPlan.manifestEntry("made_x", "/data/user/0/app/files/user-clips/made_x/made_x_sheet.png", 3, 400, 400, 12f, 392, null, 3, "[\"canonical\", \"allure\"]");
        ok("entry name", m.contains("[clips.made_x]"));
        ok("entry frames", m.split("\\[\\[clips.made_x.frames\\]\\]", -1).length - 1 == 3);
        ok("entry offsets", m.contains("x = 800"));
        ok("entry anchor", m.contains("anchor = [200, 392]"));
        ok("keeps source severity", m.contains("severity = 3"));
        ok("keeps source tags", m.contains("tags = [\"canonical\", \"allure\"]"));
        ok("no personal details", !m.contains("made_from") && !m.contains("request"));

        System.out.println("ClipCreatorTests: " + checks + " checks, " + fails + " failures");
        if (fails > 0) System.exit(1);
    }
}
