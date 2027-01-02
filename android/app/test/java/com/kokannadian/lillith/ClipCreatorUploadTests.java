package com.kokannadian.lillith;

import java.util.Arrays;

/** JVM tests for the phone clip creator's video upload logic and strict model-plan reading. */
public final class ClipCreatorUploadTests {
    private static int fails = 0, checks = 0;

    static void ok(String what, boolean cond) {
        checks++;
        if (!cond) { fails++; System.out.println("FAIL " + what); }
    }

    static void eq(String what, Object want, Object got) {
        checks++;
        if (!want.equals(got)) { fails++; System.out.println("FAIL " + what + ": want " + want + " got " + got); }
    }

    static int[] solid(int w, int h, int color) {
        int[] px = new int[w * h];
        Arrays.fill(px, color);
        return px;
    }

    static void rect(int[] px, int w, int x0, int y0, int x1, int y1, int color) {
        for (int y = y0; y < y1; y++) for (int x = x0; x < x1; x++) px[y * w + x] = color;
    }

    public static void main(String[] a) {
        // Limits
        ok("ok video", ClipCreatorUpload.limitProblem(10_000_000, 5_000, 1280, 720) == null);
        ok("too big", ClipCreatorUpload.limitProblem(ClipCreatorUpload.MAX_BYTES + 1, 5_000, 1280, 720) != null);
        ok("too long", ClipCreatorUpload.limitProblem(1000, ClipCreatorUpload.MAX_DURATION_MS + 1, 1280, 720) != null);
        ok("too wide", ClipCreatorUpload.limitProblem(1000, 1000, ClipCreatorUpload.MAX_SIDE + 1, 720) != null);
        ok("empty", ClipCreatorUpload.limitProblem(0, 1000, 10, 10) != null);

        // Frame count and times
        eq("1 s -> 12 frames", 12, ClipCreatorUpload.frameCount(1000));
        eq("long video capped", ClipCreatorUpload.MAX_FRAMES, ClipCreatorUpload.frameCount(60_000));
        eq("tiny video", 1, ClipCreatorUpload.frameCount(10));
        long[] t = ClipCreatorUpload.sampleTimesUs(4000, 4);
        eq("sample times", "[500000, 1500000, 2500000, 3500000]", Arrays.toString(t));
        ok("times inside", t[3] < 4_000_000);

        // Sizes
        eq("decode size small kept", "[640, 360]", Arrays.toString(ClipCreatorUpload.decodeSize(640, 360)));
        eq("decode size big", "[800, 450]", Arrays.toString(ClipCreatorUpload.decodeSize(1920, 1080)));
        int[] fit = ClipCreatorUpload.fitRect(800, 450);
        ok("fit inside canvas", fit[0] >= 0 && fit[0] + fit[2] <= 400 && fit[1] >= 0 && fit[1] + fit[3] <= ClipCreatorUpload.BASELINE);
        eq("fit bottom on baseline", ClipCreatorUpload.BASELINE, fit[1] + fit[3]);
        int[] tall = ClipCreatorUpload.fitRect(300, 392);
        eq("tall keeps height", 392, tall[3]);

        // Backgrounds
        int W = 80, H = 80;
        int white = 0xffffffff, green = 0xff20c020, red = 0xffc02020;
        int[] f = solid(W, H, white);
        rect(f, W, 30, 20, 50, 70, red);
        eq("plain keyed", "plain", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_PLAIN));
        eq("corner transparent", 0, f[0] >>> 24);
        eq("subject opaque", 255, f[40 * W + 40] >>> 24);

        f = solid(W, H, green);
        rect(f, W, 30, 20, 50, 70, red);
        eq("green keyed", "green", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_GREEN));
        eq("green corner transparent", 0, f[0] >>> 24);

        f = solid(W, H, white);
        eq("white is not green", "not green", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_GREEN));
        eq("not green stays opaque", 255, f[0] >>> 24);

        f = solid(W, H, white);
        rect(f, W, 0, 0, 40, 40, 0xff101010);
        rect(f, W, 40, 40, 80, 80, 0xff3050c0);
        eq("busy background not plain", "not plain", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_PLAIN));
        eq("busy stays opaque", 255, f[70 * W + 5] >>> 24);

        f = solid(W, H, white);
        eq("keep", "kept", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_KEEP));
        eq("keep opaque", 255, f[0] >>> 24);

        f = solid(W, H, 0x00ffffff);
        eq("real alpha kept", "alpha", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_ALPHA));
        eq("alpha unchanged", 0, f[0] >>> 24);
        f = solid(W, H, white);
        eq("no alpha reported", "no transparency", ClipCreatorUpload.applyBackground(f, W, H, ClipCreatorUpload.BG_ALPHA));

        // Refusals
        ok("minor refused", ClipCreatorUpload.refusal("slow loop of a child", false) != null);
        ok("young-looking refused", ClipCreatorUpload.refusal("young-looking character waving", true) != null);
        ok("teen refused", ClipCreatorUpload.refusal("teen dance", false) != null);
        ok("upload sexual refused", ClipCreatorUpload.refusal("make it nude", true) != null);
        ok("upload seductive refused", ClipCreatorUpload.refusal("seductive zoom", true) != null);
        ok("upload deepfake refused", ClipCreatorUpload.refusal("deepfake", true) != null);
        ok("upload neutral ok", ClipCreatorUpload.refusal("slow ping-pong loop", true) == null);
        ok("her clip adult sexual ok", ClipCreatorUpload.refusal("slow seductive strip tease", false) == null);
        ok("real person sexual refused", ClipCreatorUpload.refusal("nude celebrity", false) != null);
        ok("null ok", ClipCreatorUpload.refusal(null, true) == null);

        // Strict model plan
        ClipCreatorPlan.Recipe base = new ClipCreatorPlan.Recipe();
        ClipCreatorPlan.Recipe r = ClipCreatorUpload.parseModelPlan("{\"speed\": 0.5, \"reverse\": true, \"ping_pong\": false, \"zoom\": 1.5, \"join\": false}", base);
        ok("valid plan", r != null && r.speed == 0.5f && r.reverse && !r.pingPong && r.zoom == 1.5f && !r.join);
        r = ClipCreatorUpload.parseModelPlan("```json\n{\"ping_pong\": true}\n```", base);
        ok("fenced plan, missing keys keep base", r != null && r.pingPong && r.speed == 1f);
        r = ClipCreatorUpload.parseModelPlan("  { \"zoom\" : 2 }  ", base);
        ok("whitespace", r != null && r.zoom == 2f);
        String[] bad = {
            "", "sure! here is the plan", "{}", "[]",
            "{\"speed\": 0.5, \"cmd\": 1}",
            "{\"speed\": 9}", "{\"speed\": 0.1}", "{\"zoom\": 3}", "{\"zoom\": 0.5}",
            "{\"reverse\": \"yes\"}", "{\"reverse\": 1}", "{\"speed\": \"slow\"}",
            "{\"speed\": 1, \"speed\": 2}",
            "{\"speed\": 1,}", "{speed: 1}", "{\"speed\": 1} and then", "Here: {\"speed\": 1}",
            "{\"speed\": 1, \"zoom\": {\"z\": 1}}", "{\"speed\": NaN}", "{\"speed\": 1e1}",
            "```python\n{\"speed\": 1}\n```",
        };
        for (String b : bad) ok("invalid plan rejected: " + b, ClipCreatorUpload.parseModelPlan(b, base) == null);
        ok("null rejected", ClipCreatorUpload.parseModelPlan(null, base) == null);
        ok("base untouched", base.speed == 1f && !base.reverse);

        System.out.println("ClipCreatorUploadTests: " + checks + " checks, " + fails + " failures");
        if (fails > 0) System.exit(1);
    }
}
