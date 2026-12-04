package com.kokannadian.lillith.qsec;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Review tests for the root-fix path that go further than {@link QsecTests}: they run the
 * real {@link RootRemedy.SuRunner} against fake {@code su} / {@code settings} / {@code dpm}
 * scripts (on PATH, state in $FAKE_STATE; see qsec-tests.sh) so the bytes that reach a real
 * shell are checked, not just the strings the code builds. Also token expiry/binding, undo
 * replay, su hang / denial, runner crashes, and malformed baselines.
 *
 *   android/qsec-tests.sh   (runs this after QsecTests)
 */
public final class QsecReviewTests {
    private static int fails = 0;
    private static int checks = 0;
    private static File state;

    static void check(String name, boolean ok) {
        checks++;
        if (ok) {
            System.out.println("  ok   " + name);
        } else {
            System.out.println("  FAIL " + name);
            fails++;
        }
    }

    static String get(String f) throws IOException {
        File x = new File(state, f);
        return x.isFile() ? new String(Files.readAllBytes(x.toPath()), StandardCharsets.UTF_8) : "";
    }

    static void put(String f, String v) throws IOException {
        Files.write(new File(state, f).toPath(), v.getBytes(StandardCharsets.UTF_8));
    }

    static void reset() throws IOException {
        File[] l = state.listFiles();
        if (l != null) for (File x : l) x.delete();
    }

    static RootRemedy.Plan plan(String label, String cmd, String undo, String backup) throws Exception {
        return RootRemedy.plan(Fix.root(label, cmd, undo, backup));
    }

    static Fix rootFix(List<Finding> l, String kind, String subjectPrefix, String cmdPrefix) {
        for (Finding f : l) {
            if (!f.kind.equals(kind) || !f.subject.startsWith(subjectPrefix)) continue;
            for (Fix x : f.fixes) if (x.kind == Fix.Kind.ROOT && x.command.startsWith(cmdPrefix)) return x;
        }
        return null;
    }

    static boolean refused(RootRemedy rr, RootRemedy.Plan p, RootRemedy.ConfirmToken t, boolean rooted) {
        try {
            rr.apply(p, t, rooted);
            return false;
        } catch (RootRemedy.RemedyException e) {
            return true;
        }
    }

    static List<String> lines(File f) throws IOException {
        return f.isFile() ? Files.readAllLines(f.toPath(), StandardCharsets.UTF_8) : Collections.<String>emptyList();
    }

    public static void main(String[] args) throws Exception {
        String st = System.getenv("FAKE_STATE");
        if (st == null) {
            System.err.println("run via android/qsec-tests.sh (needs fake su on PATH and FAKE_STATE)");
            System.exit(2);
        }
        state = new File(st);
        File tmp = Files.createTempDirectory("qsec-review").toFile();
        int n = 0;

        // 1. the dialog's `su -c '<cmd>'` parses, in a real shell, to exactly the argv we exec
        for (String cmd : new String[] {
            "settings put secure enabled_accessibility_services 'a:b'",
            "echo it's \"q\" $HOME `id` $(x) \\ ü ñ 日本",
            "a  b   c", "'", "''", "x'y'z"}) {
            RootRemedy.Plan p = plan("t", cmd, null, null);
            String shown = p.commandLine();
            check("shown == su -c + quoted command", shown.startsWith("su -c "));
            Process pr = new ProcessBuilder("/bin/sh", "-c", "printf '%s' " + shown.substring("su -c ".length())).start();
            String out = new String(readAll(pr.getInputStream()), StandardCharsets.UTF_8);
            pr.waitFor();
            check("shell parses the shown text back to the exact command [" + (++n) + "]", out.equals(cmd));
        }

        // 2. real su round trip: fix, then undo restores the original value byte for byte
        {
            reset();
            String acc = "com.evil.bank/com.evil.bank.A11y:org.example.notes/org.example.notes.Svc";
            put("settings.secure.enabled_accessibility_services", acc);
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.accessibility = acc;
            Fix fx = rootFix(Detector.scan(dev, null), "accessibility", "com.evil", "settings put");
            check("rooted accessibility fix offered", fx != null);
            RootRemedy rr = new RootRemedy(new File(tmp, "r2"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = RootRemedy.plan(fx);
            rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
            check("fake su read the live value, then ran live-minus-target",
                    lines(new File(state, "su_cmds.log")).equals(Arrays.asList(RootRemedy.liveQueryOf(fx.undo),
                            "settings put secure enabled_accessibility_services 'org.example.notes/org.example.notes.Svc'")));
            check("service removed, the other kept",
                    get("settings.secure.enabled_accessibility_services").equals("org.example.notes/org.example.notes.Svc"));
            RootRemedy.Plan u = rr.planUndoLast();
            rr.apply(u, RootRemedy.ConfirmToken.fromTap(u), true);
            check("undo restores the original value exactly",
                    get("settings.secure.enabled_accessibility_services").equals(acc));
            // 8. a stale undo button / second dialog must not run the undo again
            put("settings.secure.enabled_accessibility_services", "changed-by-user-after-undo");
            check("undo cannot be replayed with a fresh tap",
                    refused(rr, u, RootRemedy.ConfirmToken.fromTap(u), true)
                            && get("settings.secure.enabled_accessibility_services").equals("changed-by-user-after-undo"));
        }

        // 3. `$` in a component name must not reach a root shell unquoted (it would expand)
        {
            reset();
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.admins = new ArrayList<>(Arrays.asList("com.evil.bank/.Admin$Inner"));
            Fix fx = rootFix(Detector.scan(dev, null), "device_admin", "com.evil", "dpm ");
            boolean ok = true;
            if (fx != null) {
                RootRemedy rr = new RootRemedy(new File(tmp, "r3"), new RootRemedy.SuRunner(10));
                RootRemedy.Plan p = RootRemedy.plan(fx);
                rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
                ok = get("dpm.args").trim().endsWith("com.evil.bank/.Admin$Inner");
            }
            check("`$` component: no fix, or the exact component reaches dpm", ok);
        }

        // 4. su that prints nothing and waits (e.g. an unanswered grant prompt): the limit applies
        {
            reset();
            put("su_mode", "hang");
            long t0 = System.nanoTime();
            RootRemedy.Result r = new RootRemedy.SuRunner(2).run("setenforce 1");
            long secs = (System.nanoTime() - t0) / 1_000_000_000L;
            check("hung su times out at the limit (exit 124, <10 s)", r.exit == 124 && secs < 10);
        }

        // 5. su refuses: reported, audited, no undo record, state untouched
        {
            reset();
            put("su_mode", "deny");
            put("settings.secure.x", "orig");
            RootRemedy rr = new RootRemedy(new File(tmp, "r5"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = plan("Turn off x", "settings put secure x new", "settings put secure x orig", "x was orig");
            check("denied su is a clean refusal", refused(rr, p, RootRemedy.ConfirmToken.fromTap(p), true));
            check("denied su: nothing changed, nothing to undo, failure audited",
                    get("settings.secure.x").equals("orig") && rr.planUndoLast() == null
                            && lines(rr.auditFile()).get(0).contains("\tfailed\t"));
        }

        // 6. token expiry and 7. binding to every field of the plan
        {
            QsecTests.FakeRoot fr = new QsecTests.FakeRoot();
            RootRemedy rr = new RootRemedy(new File(tmp, "r6"), fr);
            RootRemedy.Plan p = plan("L", "setenforce 1", "setenforce 0", "b1");
            check("expired tap refused",
                    refused(rr, p, RootRemedy.ConfirmToken.fromTap(p, System.currentTimeMillis() - 10 * 60_000L), true)
                            && fr.ran.isEmpty());
            check("tap from the future refused",
                    refused(rr, p, RootRemedy.ConfirmToken.fromTap(p, System.currentTimeMillis() + 10 * 60_000L), true)
                            && fr.ran.isEmpty());
            RootRemedy.Plan sameButBackup = plan("L", "setenforce 1", "setenforce 0", "b2");
            check("token bound to the backup text too",
                    refused(rr, sameButBackup, RootRemedy.ConfirmToken.fromTap(p), true) && fr.ran.isEmpty());
            RootRemedy.Plan sameButUndo = plan("L", "setenforce 1", "setenforce 1", "b1");
            check("token bound to the undo command",
                    refused(rr, sameButUndo, RootRemedy.ConfirmToken.fromTap(p), true) && fr.ran.isEmpty());
            check("fresh tap for the same plan works", runs(rr, p, fr));
        }

        // 9. a runner that blows up is a refusal + audit line, not a crash of the worker thread
        {
            final RootRemedy.RootRunner boom = c -> { throw new IllegalStateException("boom"); };
            RootRemedy rr = new RootRemedy(new File(tmp, "r9"), boom);
            RootRemedy.Plan p = plan("L", "setenforce 1", null, null);
            boolean ok;
            try {
                rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
                ok = false;
            } catch (RootRemedy.RemedyException e) {
                ok = true;
            } catch (RuntimeException e) {
                ok = false;
            }
            check("runner RuntimeException becomes a RemedyException", ok);
            check("...and is audited as failed", lines(rr.auditFile()).size() == 1 && lines(rr.auditFile()).get(0).contains("\tfailed\t"));
        }

        // 10. what the dialog shows must be what runs: no control / bidi characters
        for (String bad : new String[] {"setenforce 1\nid", "setenforce 1\r", "setenforce \u202e1", "set\u0000enforce 1", "setenforce 1\u200b"}) {
            boolean refusedPlan;
            try {
                plan("L", bad, null, null);
                refusedPlan = false;
            } catch (RootRemedy.RemedyException e) {
                refusedPlan = true;
            }
            check("plan refuses hidden characters [" + bad.replace("\n", "\\n").replace("\r", "\\r").replaceAll("[^\\x20-\\x7e]", "?") + "]", refusedPlan);
        }

        // 11. malformed / torn baseline: start over instead of crashing the scan thread
        {
            File bf = new File(tmp, "baseline.properties");
            Files.write(bf.toPath(), "created=1\napps=a,b\nadmins=\\u12zz\n".getBytes(StandardCharsets.UTF_8));
            Baseline b = null;
            boolean threw = false;
            try {
                b = Baseline.load(bf);
            } catch (RuntimeException e) {
                threw = true;
            }
            check("malformed baseline loads as null", !threw && b == null);
            Baseline.capture(QsecTests.clean(), 5).save(bf);
            check("baseline round-trips and leaves no .tmp",
                    Baseline.load(bf) != null && !new File(bf.getPath() + ".tmp").exists());
        }

        // 12. double tap: two threads, one token -> one run
        {
            final AtomicInteger runs = new AtomicInteger();
            final RootRemedy.RootRunner slow = c -> {
                runs.incrementAndGet();
                try {
                    Thread.sleep(200);
                } catch (InterruptedException ignored) {
                    // test only
                }
                return new RootRemedy.Result(0, "ok");
            };
            final RootRemedy rr = new RootRemedy(new File(tmp, "r12"), slow);
            final RootRemedy.Plan p = plan("L", "setenforce 1", "setenforce 0", "b");
            final RootRemedy.ConfirmToken tok = RootRemedy.ConfirmToken.fromTap(p);
            final CountDownLatch go = new CountDownLatch(1);
            Thread[] t = new Thread[4];
            for (int i = 0; i < t.length; i++) {
                t[i] = new Thread(() -> {
                    try {
                        go.await();
                        rr.apply(p, tok, true);
                    } catch (Exception ignored) {
                        // refused is expected for all but one
                    }
                });
                t[i].start();
            }
            go.countDown();
            for (Thread x : t) x.join();
            check("one token runs the command once even when tapped concurrently", runs.get() == 1);
        }

        // 13. backup cannot be written -> nothing runs
        {
            File notADir = new File(tmp, "file-not-dir");
            Files.write(notADir.toPath(), new byte[] {1});
            QsecTests.FakeRoot fr = new QsecTests.FakeRoot();
            RootRemedy rr = new RootRemedy(notADir, fr);
            RootRemedy.Plan p = plan("L", "setenforce 1", "setenforce 0", "b");
            check("no backup, no run", refused(rr, p, RootRemedy.ConfirmToken.fromTap(p), true) && fr.ran.isEmpty());
        }


        // 14. undo restores the value read at Run time, not the scan-time list
        {
            reset();
            String scan = "com.evil.bank/com.evil.bank.A11y:org.example.notes/org.example.notes.Svc";
            String live = "com.later/.Y:com.evil.bank/com.evil.bank.A11y:org.example.notes/org.example.notes.Svc";
            put("settings.secure.enabled_accessibility_services", live);
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.accessibility = scan;
            Fix fx = rootFix(Detector.scan(dev, null), "accessibility", "com.evil", "settings put");
            RootRemedy rr = new RootRemedy(new File(tmp, "r14"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = RootRemedy.plan(fx);
            rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
            RootRemedy.Plan u = rr.planUndoLast();
            String want = "settings put secure enabled_accessibility_services " + Detector.q(live);
            check("undo command is settings put of the exact live value, not the scan-time list",
                    u != null && u.command.equals(want));
            rr.apply(u, RootRemedy.ConfirmToken.fromTap(u), true);
            check("undo restores the live pre-change value byte for byte",
                    get("settings.secure.enabled_accessibility_services").equals(live));
        }

        // 15. appops: live mode 'default' (not hardcoded 'allow') round-trips through undo
        {
            reset();
            put("appops.com.evil.bank.SYSTEM_ALERT_WINDOW", "default");
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.apps.add(new DeviceFacts.AppInfo("com.evil.bank", "Bank Update", false, 200,
                    Collections.<String>emptyList(), true, true));
            List<Finding> found = Detector.scan(dev, null);
            Fix ov = rootFix(found, "overlay", "com.evil", "appops set");
            Fix inst = rootFix(found, "install_unknown", "com.evil", "appops set");
            check("overlay undo is a live-mode template, not hardcoded allow",
                    ov != null && ov.undo.equals("appops set com.evil.bank SYSTEM_ALERT_WINDOW {value}")
                            && RootRemedy.liveQueryOf(ov.undo).equals("appops get com.evil.bank SYSTEM_ALERT_WINDOW"));
            check("install-unknown undo is a live-mode template, not hardcoded allow",
                    inst != null && inst.undo.equals("appops set com.evil.bank REQUEST_INSTALL_PACKAGES {value}")
                            && RootRemedy.liveQueryOf(inst.undo).equals("appops get com.evil.bank REQUEST_INSTALL_PACKAGES"));
            RootRemedy rr = new RootRemedy(new File(tmp, "r15"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = RootRemedy.plan(ov);
            rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
            check("overlay set to ignore", get("appops.com.evil.bank.SYSTEM_ALERT_WINDOW").equals("ignore"));
            RootRemedy.Plan u = rr.planUndoLast();
            check("overlay undo restores default, not allow",
                    u != null && u.command.equals("appops set com.evil.bank SYSTEM_ALERT_WINDOW default"));
            rr.apply(u, RootRemedy.ConfirmToken.fromTap(u), true);
            check("overlay mode is default again", get("appops.com.evil.bank.SYSTEM_ALERT_WINDOW").equals("default"));

            put("appops.com.evil.bank.REQUEST_INSTALL_PACKAGES", "default");
            RootRemedy.Plan p2 = RootRemedy.plan(inst);
            rr.apply(p2, RootRemedy.ConfirmToken.fromTap(p2), true);
            RootRemedy.Plan u2 = rr.planUndoLast();
            check("install-unknown undo restores default, not allow",
                    u2 != null && u2.command.equals("appops set com.evil.bank REQUEST_INSTALL_PACKAGES default"));
            rr.apply(u2, RootRemedy.ConfirmToken.fromTap(u2), true);
            check("install-unknown mode is default again",
                    get("appops.com.evil.bank.REQUEST_INSTALL_PACKAGES").equals("default"));
        }

        // 16. appops parse: real formats, including default / empty / "No operations"
        {
            check("parse appops 'OP: default'", RootRemedy.parseAppopsMode("SYSTEM_ALERT_WINDOW: default").equals("default"));
            check("parse appops 'OP: allow; time=...'",
                    RootRemedy.parseAppopsMode("SYSTEM_ALERT_WINDOW: allow; time=+5m0s0ms ago").equals("allow"));
            check("parse appops Uid mode line",
                    RootRemedy.parseAppopsMode("Uid mode: SYSTEM_ALERT_WINDOW: ignore").equals("ignore"));
            check("parse appops empty -> default", RootRemedy.parseAppopsMode("").equals("default"));
            check("parse appops no operations -> default", RootRemedy.parseAppopsMode("No operations.").equals("default"));
            check("formatLive quotes a settings value",
                    RootRemedy.formatLive("settings get secure enabled_accessibility_services", "a:b").equals("'a:b'"));
        }

        // 17. last-N history through the real su runner, each undo restores its own live value
        {
            reset();
            RootRemedy rr = new RootRemedy(new File(tmp, "r17"), new RootRemedy.SuRunner(10));
            for (int i = 1; i <= 3; i++) {
                put("settings.global.k" + i, "old" + i);
                RootRemedy.Plan hp = RootRemedy.plan(Fix.root("fix-" + i,
                        "settings put global k" + i + " new" + i,
                        "settings put global k" + i + " {value}",
                        "k" + i));
                rr.apply(hp, RootRemedy.ConfirmToken.fromTap(hp), true);
            }
            check("three undoable fixes in history", rr.undoCount() == 3);
            RootRemedy.Plan u3 = rr.planUndoLast();
            rr.apply(u3, RootRemedy.ConfirmToken.fromTap(u3), true);
            check("undo 3 restores its own live value; 1 and 2 still undoable",
                    get("settings.global.k3").equals("old3") && rr.undoCount() == 2
                            && get("settings.global.k2").equals("new2") && get("settings.global.k1").equals("new1"));
            RootRemedy.Plan u2 = rr.planUndoLast();
            rr.apply(u2, RootRemedy.ConfirmToken.fromTap(u2), true);
            check("undo 2 next, then 1 remains with its live value",
                    get("settings.global.k2").equals("old2") && rr.undoCount() == 1
                            && rr.planUndoLast().command.equals("settings put global k1 'old1'"));
        }


        // 18. SuRunner keeps stdout only: a warning on stderr is not the live value
        {
            reset();
            put("settings.secure.enabled_accessibility_services",
                    "org.example.notes/org.example.notes.Svc:com.evil.bank/com.evil.bank.A11y");
            RootRemedy.Result raw = new RootRemedy.SuRunner(10).run(
                    "printf '%s' 'org.example.notes/org.example.notes.Svc'; echo 'su: Magisk: warning on stderr' >&2");
            check("SuRunner result is stdout only, trimmed, no stderr warning",
                    raw.exit == 0 && raw.out.equals("org.example.notes/org.example.notes.Svc")
                            && !raw.out.contains("Magisk") && !raw.out.contains("warning"));
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.accessibility = "org.example.notes/org.example.notes.Svc:com.evil.bank/com.evil.bank.A11y";
            Fix fx = rootFix(Detector.scan(dev, null), "accessibility", "com.evil", "settings put");
            RootRemedy rr = new RootRemedy(new File(tmp, "r18"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = RootRemedy.plan(fx);
            rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
            String bak = new String(Files.readAllBytes(new File(tmp, "r18/backups/" + p.id + ".txt").toPath()), StandardCharsets.UTF_8);
            RootRemedy.Plan u = rr.planUndoLast();
            check("stderr Magisk warning is not saved as the live undo",
                    u != null && u.command.equals("settings put secure enabled_accessibility_services "
                            + Detector.q("org.example.notes/org.example.notes.Svc:com.evil.bank/com.evil.bank.A11y"))
                            && !u.command.contains("Magisk") && !bak.contains("Magisk") && !bak.contains("warning on stderr"));
        }

        // 19. junk live output is refused: the fix does not run and the reason is audited
        {
            reset();
            put("settings.secure.enabled_accessibility_services", "good" + "\n" + "bad; rm");
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.accessibility = "com.evil.bank/com.evil.bank.A11y";
            Fix fx = rootFix(Detector.scan(dev, null), "accessibility", "com.evil", "settings put");
            RootRemedy rr = new RootRemedy(new File(tmp, "r19"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = RootRemedy.plan(fx);
            check("junk multi-line live value refuses the fix",
                    refused(rr, p, RootRemedy.ConfirmToken.fromTap(p), true)
                            && get("settings.secure.enabled_accessibility_services").equals("good" + "\n" + "bad; rm")
                            && rr.planUndoLast() == null);
            List<String> aud = lines(rr.auditFile());
            check("junk live value is audited as failed, command never applied",
                    aud.size() == 1 && aud.get(0).contains("\tfailed\t") && !aud.get(0).contains("\tapplied\t"));
        }

        // 20. settings get null (unset) undoes with settings delete, not put 'null'
        {
            reset();
            // no settings file: fake settings get prints literal null
            QsecTests.Fake dev = QsecTests.clean();
            dev.files.add("/system/xbin/su");
            dev.accessibility = "com.evil.bank/com.evil.bank.A11y";
            Fix fx = rootFix(Detector.scan(dev, null), "accessibility", "com.evil", "settings put");
            RootRemedy rr = new RootRemedy(new File(tmp, "r20"), new RootRemedy.SuRunner(10));
            RootRemedy.Plan p = RootRemedy.plan(fx);
            // live list unset (null): the service is already off, so nothing is written (PR19-1)
            check("live null: fix refused, key left unset, nothing to undo",
                    refused(rr, p, RootRemedy.ConfirmToken.fromTap(p), true)
                            && !new File(state, "settings.secure.enabled_accessibility_services").isFile()
                            && rr.planUndoLast() == null);
            // the null -> settings delete undo itself, end to end through real su
            Fix gfx = Fix.root("adb off", "settings put global adb_enabled 0", "settings put global adb_enabled {value}", "adb");
            RootRemedy.Plan gp = RootRemedy.plan(gfx);
            rr.apply(gp, RootRemedy.ConfirmToken.fromTap(gp), true);
            RootRemedy.Plan u = rr.planUndoLast();
            check("undo for an unset key is settings delete, not put null",
                    u != null && u.command.equals("settings delete global adb_enabled")
                            && !u.command.contains("null") && !u.command.contains("put"));
            rr.apply(u, RootRemedy.ConfirmToken.fromTap(u), true);
            RootRemedy.Result after = new RootRemedy.SuRunner(10).run("settings get global adb_enabled");
            check("undo delete leaves the key unset (get prints null)",
                    after.exit == 0 && after.out.equals("null")
                            && !new File(state, "settings.global.adb_enabled").isFile()
                            && rr.planUndoLast() == null);
        }

        // 21. AndroidFacts-style exec: stderr noise does not change a detector reading
        {
            // same stdout-only pattern AndroidFacts.exec uses; fake getprop writes noise to stderr
            Process pr = new ProcessBuilder("sh", "-c", "printf 'green'; echo 'getprop: warning' >&2").start();
            pr.getErrorStream().close();
            String out = new String(readAll(pr.getInputStream()), StandardCharsets.UTF_8).trim();
            pr.waitFor();
            QsecTests.Fake dev = QsecTests.clean();
            dev.props.put("ro.boot.verifiedbootstate", out);
            check("stderr noise does not change a detector reading",
                    out.equals("green") && Detector.scan(dev, null).isEmpty());
        }

        System.out.println("QsecReviewTests: " + checks + " checks");
        if (fails > 0) {
            System.err.println("FAIL: " + fails + " assertion(s)");
            System.exit(1);
        }
        System.out.println("QsecReviewTests: all passed");
    }

    static boolean runs(RootRemedy rr, RootRemedy.Plan p, QsecTests.FakeRoot fr) throws Exception {
        rr.apply(p, RootRemedy.ConfirmToken.fromTap(p), true);
        return fr.ran.size() == 1;
    }

    static byte[] readAll(java.io.InputStream in) throws IOException {
        java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
        byte[] b = new byte[4096];
        int r;
        while ((r = in.read(b)) > 0) o.write(b, 0, r);
        return o.toByteArray();
    }
}
