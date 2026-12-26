package com.kokannadian.lillith.voice;

import java.io.File;
import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/** Tag mapping, take alternation, stop/safeword, oops limits, voices, display. usage: CandiVoiceTests SFX_DIR REFS_DIR */
public final class CandiVoiceTests {
    private static int fail;

    static void check(boolean ok, String what) {
        System.out.println((ok ? "ok   " : "FAIL ") + what);
        if (!ok) fail++;
    }

    static String plan(String t, double chance) {
        StringBuilder b = new StringBuilder();
        for (VoiceSounds.Item it : VoiceSounds.plan(t, chance, true, new Random(1))) {
            if (b.length() > 0) b.append(" | ");
            b.append(it.text).append(" <").append(String.join(",", it.before)).append("> <")
                    .append(String.join(",", it.after)).append(">");
        }
        return b.toString();
    }

    static final class Rec implements PcmSink {
        final List<float[]> writes = new ArrayList<>();
        int flushes;
        public synchronized boolean write(float[] pcm, int off, int len, SpeechQueue.Cancel c) {
            if (c.cancelled()) return false;
            float[] x = new float[len];
            System.arraycopy(pcm, off, x, 0, len);
            writes.add(x);
            return true;
        }
        public synchronized void flushNow() {
            flushes++;
        }
        public void drain(SpeechQueue.Cancel c) {}
        synchronized int samples() {
            int n = 0;
            for (float[] w : writes) n += w.length;
            return n;
        }
    }

    public static void main(String[] a) throws Exception {
        File sfx = new File(a[0]);
        File refs = new File(a[1]);

        // ---- tag mapping, same as desktop sounds.plan (chance 0) ----
        check(plan("*slurps* Hi, babe. *moans*", 0).equals("Hi, babe. <suck> <moan>"), "action lands where written");
        check(plan("*slurps*", 0).equals(" <suck> <>"), "sound-only line");
        check(plan("[slurps] Hi, babe. [seductive] [moans]", 0).equals("Hi, babe. <suck> <moan>"), "v4 tags play, unmatched tag never read");
        String ko = "[drooling giggling] ohhh hi daddy[sloshing and wet smearing][giggles high pitched] \"round 2\" "
                + "[Repeated in sloopy wet oral gagging]   glck....glkk....glckkkk  glck....glkk [high pitch gasping for air] god yes!";
        check(plan(ko, 0).equals("ohhh hi daddy <drool> <drool,giggle> | \"round 2\" <> <throat,gasp> | god yes! <> <>"),
                "Ko's format: " + plan(ko, 0));
        String[] sc = {"plays with his cum", "lets his cum drool down her chin", "rides him hard", "drops to her knees",
            "her top slips off, oops", "my bikini strap snaps", "climbs on top, slips out"};
        String[] want = {"cumplay", "cumplay", "ride", "knees", "oops", "oops", null};
        boolean ok = true;
        for (int i = 0; i < sc.length; i++) ok &= java.util.Objects.equals(VoiceSounds.kindOf(sc[i]), want[i]);
        check(ok, "scenes map");
        check(VoiceSounds.kindOf("stops sucking") == null && VoiceSounds.kindOf("winks") == null, "negated/unrelated actions silent");
        check(plan(OopsCue.LINE, 0).equals(" <oops> <>"), "oops line plays the oops scene only");
        check(plan("**suck** it", 0).equals("suck it <> <>"), "bold is not an action");
        check(plan("```\n*slurps*\n```", 0).isEmpty(), "code left out");
        check(plan("*winks*", 0).isEmpty(), "winks stay empty");
        boolean scenes = true;
        for (int i = 0; i < 60; i++) {
            for (VoiceSounds.Item it : VoiceSounds.plan("Hi there, my sweet babe.", 1.0, true, new Random(i))) {
                for (String k : it.after) scenes &= !VoiceSounds.isScene(k);
                for (String k : it.before) scenes &= !VoiceSounds.isScene(k);
            }
        }
        check(scenes, "scenes never sprinkled");
        boolean spr = true;
        for (VoiceSounds.Item it : VoiceSounds.plan("Hi there, my sweet babe. How are you today?", 1.0, true, new Random(3))) {
            spr &= !it.after.isEmpty();
        }
        check(spr, "sprinkled at 1.0");
        check(plan("Okay, stopping. You alright, Ko? [giggles]", 1.0).indexOf("giggle") < 0, "safeword line gets no sounds");
        check(plan("[moans] Error: the file failed to save.", 1.0).indexOf("moan") < 0, "serious line gets no sounds");
        check(plan("[giggles] Hi", 0.7).length() > 0 && VoiceSounds.plan("[giggles] Hi", 0.7, false, new Random(1)).get(0).before.isEmpty(),
                "no clips installed: no sounds");

        // ---- display hides tags ----
        check(VoiceSounds.forDisplay("[giggles] Hi, babe. [long moan]").equals("Hi, babe."), "tags hidden in bubble");
        check(VoiceSounds.forDisplay(OopsCue.LINE).isEmpty(), "oops tag hidden");
        check(VoiceSounds.forDisplay("Item [1] is fine").equals("Item [1] is fine"), "[1] stays");

        // ---- voices ----
        VoiceChoices.Choice d = VoiceChoices.byKey(null);
        check(d.key.equals("lillith") && d.embedding.equals("candi") && d.speed == 1.2 && d.pitch == 3.5 && d.gapScale == 0.4,
                "default voice is Candi (candi.npy, 1.2, +3.5, 0.4)");
        boolean all = true;
        for (String k : new String[] {"bimbo_carolin", "bimbo_maya", "bimbo_valerie", "bimbo_eve", "lillith_deep", "maya",
                "valerie", "eve", "alea", "lillith_android"}) {
            boolean found = false;
            for (VoiceChoices.Choice c : VoiceChoices.selectable()) found |= c.key.equals(k);
            all &= found;
        }
        check(all, "other voices stay selectable");
        check(VoiceChoices.byKey("lillith_android").embedding.equals("lillith") && !VoiceChoices.byKey("lillith_android").clean,
                "previous Android voice kept");

        // ---- sound bank: decode + alternation ----
        SoundBank bank = new SoundBank(sfx, new Random(5));
        check(bank.hasClips(), "sound clips load");
        for (String k : VoiceSounds.SCENES) check(bank.takes(k) >= 1, "scene shipped: " + k);
        for (String k : VoiceSounds.KINDS) check(bank.takes(k) >= 3, "kind has 3+ clips: " + k + " (" + bank.takes(k) + ")");
        for (String k : new String[] {"oops", "giggle", "cumplay"}) {
            int prev = -1;
            boolean alt = true;
            for (int i = 0; i < 200; i++) {
                int idx = bank.pickIndex(k);
                if (bank.takes(k) > 1 && idx == prev) alt = false;
                prev = idx;
            }
            check(alt, "never the same take twice running: " + k);
        }
        float[] o1 = bank.pick("oops");
        check(o1 != null && o1.length > 24000 * 5, "oops scene decodes (" + (o1 == null ? 0 : o1.length) + " samples)");
        // decode fidelity vs the desktop s16le
        double worst = 99;
        for (File f : sfx.listFiles()) {
            byte[] raw = java.nio.file.Files.readAllBytes(new File(refs, f.getName().replace(".adpcm", ".s16le")).toPath());
            float[] x = SoundBank.decode(java.nio.file.Files.readAllBytes(f.toPath()));
            double sig = 0, err = 0;
            for (int i = 0; i < x.length && i * 2 + 1 < raw.length; i++) {
                double s = (short) ((raw[2 * i] & 255) | raw[2 * i + 1] << 8) / 32768.0;
                sig += s * s;
                err += (s - x[i]) * (s - x[i]);
            }
            worst = Math.min(worst, 10 * Math.log10(sig / Math.max(err, 1e-12)));
        }
        check(worst > 12, "ADPCM decode close to desktop clips (worst SNR " + Math.round(worst) + " dB)");

        // ---- stop / safeword cuts queued sound at once ----
        Rec sink = new Rec();
        SpeechQueue q = new SpeechQueue(null, m -> { });
        SoundEngine eng = new SoundEngine(bank, sink);
        q.setEngine(eng);
        q.say("[plays with his cum]");
        long t0 = System.currentTimeMillis();
        while (sink.samples() < 24000 / 2 && System.currentTimeMillis() - t0 < 10000) Thread.sleep(10);
        check(sink.samples() > 0, "scene starts playing");
        q.stop("typed safeword");
        int at = sink.samples();
        Thread.sleep(300);
        check(sink.samples() - at <= 24000 / 50, "safeword stops the sound within one slice (" + (sink.samples() - at) + " samples after)");
        check(sink.flushes > 0, "safeword flushes the output");
        q.say("[giggles]");
        Thread.sleep(300);
        check(sink.samples() - at > 24000 / 2, "a new line after the stop still speaks");
        q.close();

        // ---- oops limits ----
        OopsCue c = new OopsCue();
        check(!c.poll(0, "idle", false, false, false), "no oops clip, nothing");
        check(c.poll(100, "oops_drop_bend", false, false, false), "oops clip start plays it");
        check(!c.poll(150, "oops_drop_bend", false, false, false), "once per clip");
        c.poll(200, "idle", false, false, false);
        check(!c.poll(300, "xmas_oops_strap_catch_giggle", false, false, false), "not again so soon by herself");
        c.poll(400, "idle", false, false, false);
        c.userPicked(500);
        check(c.poll(600, "oops_perch_slip", false, false, false), "always when the user picks it");
        c.poll(700, "idle", false, false, false);
        OopsCue h = new OopsCue();
        h.userPicked(0);
        check(!h.poll(10, "oops_drop_bend", true, false, false), "silent after the safeword, even when picked");
        OopsCue t = new OopsCue();
        check(!t.poll(10, "oops_drop_bend", false, true, false), "silent while talking");
        OopsCue s = new OopsCue();
        check(!s.poll(10, "oops_drop_bend", false, false, true), "silent while asleep");
        OopsCue e = new OopsCue();
        check(e.poll(0, "oops_drop_bend", false, false, false), "first");
        e.poll(1, "idle", false, false, false);
        check(!e.poll(599_999, "oops_drop_bend", false, false, false), "under 10 minutes: no");
        e.poll(600_000, "idle", false, false, false);
        check(e.poll(600_001, "oops_drop_bend", false, false, false), "after 10 minutes: yes");

        System.out.println(fail == 0 ? "ALL PASS" : fail + " FAILED");
        System.exit(fail == 0 ? 0 : 1);
    }

    /** Plays sound-only lines through the real PocketEngine playback path with a fake TTS-free engine. */
    static final class SoundEngine implements SpeechQueue.Engine {
        final SoundBank bank;
        final Rec sink;
        final LinkedQueue play = new LinkedQueue();
        SoundEngine(SoundBank b, Rec s) {
            bank = b;
            sink = s;
            Thread t = new Thread(() -> {
                while (true) {
                    Object[] it = play.take();
                    SpeechQueue.Cancel c = (SpeechQueue.Cancel) it[0];
                    float[] x = (float[]) it[1];
                    for (int off = 0; off < x.length && !c.cancelled(); off += 480) {
                        if (!sink.write(x, off, Math.min(480, x.length - off), c)) break;
                    }
                }
            });
            t.setDaemon(true);
            t.start();
        }
        public void speak(String text, SpeechQueue.Cancel c) {
            for (VoiceSounds.Item it : VoiceSounds.plan(text, 0, true, new Random(2))) {
                List<float[]> parts = new ArrayList<>();
                for (String k : it.before) parts.add(bank.pick(k));
                for (String k : it.after) parts.add(bank.pick(k));
                for (float[] x : parts) if (x != null && !c.cancelled()) play.add(new Object[] {c, x});
            }
        }
        public void stopNow() {
            play.clear();
            sink.flushNow();
        }
        public String name() {
            return "sounds";
        }
    }

    static final class LinkedQueue {
        final java.util.concurrent.LinkedBlockingQueue<Object[]> q = new java.util.concurrent.LinkedBlockingQueue<>();
        void add(Object[] o) {
            q.add(o);
        }
        void clear() {
            q.clear();
        }
        Object[] take() {
            try {
                return q.take();
            } catch (InterruptedException e) {
                throw new RuntimeException(e);
            }
        }
    }
}
