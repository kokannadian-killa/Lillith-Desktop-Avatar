package com.kokannadian.lillith.qsec;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * JVM tests for QuantumSec on Android with a fake device (no phone, no root,
 * no network): every detector, the baseline round trip, deep-link fixes,
 * root fixes gated on a tap token + rooted device, backup, audit and undo.
 *
 *   android/qsec-tests.sh
 */
public final class QsecTests {
    private static int fails = 0;
    private static int checks = 0;

    static final class Fake implements DeviceFacts {
        final Set<String> files = new HashSet<>();
        final Map<String, String> props = new HashMap<>();
        final Map<String, String> text = new HashMap<>();
        final Map<String, String> globals = new HashMap<>();
        String selinux = "Enforcing";
        List<String> admins = new ArrayList<>();
        String accessibility = "";
        List<AppInfo> apps = new ArrayList<>();

        public boolean exists(String p) { return files.contains(p); }
        public String prop(String k) { String v = props.get(k); return v == null ? "" : v; }
        public String read(String p) { return text.get(p); }
        public String selinux() { return selinux; }
        public String global(String k) { String v = globals.get(k); return v == null ? "" : v; }
        public List<String> deviceAdmins() { return admins; }
        public String enabledAccessibility() { return accessibility; }
        public List<AppInfo> apps() { return apps; }
        public String selfPackage() { return "com.kokannadian.lillith"; }
    }

    static final class FakeRoot implements RootRemedy.RootRunner {
        final List<String> ran = new ArrayList<>();
        final Map<String, String> answers = new HashMap<>();
        int exit = 0;
        String out = "ok";
        public RootRemedy.Result run(String c) {
            ran.add(c);
            if (answers.containsKey(c)) return new RootRemedy.Result(0, answers.get(c));
            return new RootRemedy.Result(exit, out);
        }
    }

    static Fake clean() {
        Fake f = new Fake();
        f.props.put("ro.secure", "1");
        f.props.put("ro.debuggable", "0");
        f.props.put("ro.build.tags", "release-keys");
        f.props.put("ro.boot.verifiedbootstate", "green");
        f.props.put("ro.boot.flash.locked", "1");
        f.text.put("/proc/mounts", "/dev/block/dm-0 / ext4 ro,seclabel,relatime 0 0\n/dev/block/dm-1 /vendor ext4 ro,seclabel 0 0\n/dev/block/sda1 /data f2fs rw,nosuid 0 0\n");
        f.globals.put("adb_enabled", "0");
        f.apps.add(new DeviceFacts.AppInfo("com.android.settings", "Settings", true, 1, Collections.<String>emptyList(), false, false));
        f.apps.add(new DeviceFacts.AppInfo("org.example.notes", "Notes", false, 10, Collections.<String>emptyList(), false, false));
        f.apps.add(new DeviceFacts.AppInfo("com.kokannadian.lillith", "Lillith", false, 10, Collections.<String>emptyList(), true, false));
        return f;
    }

    static boolean has(List<Finding> l, String kind, Severity s) {
        for (Finding x : l) if (x.kind.equals(kind) && (s == null || x.severity == s)) return true;
        return false;
    }

    static Finding get(List<Finding> l, String kind) {
        for (Finding x : l) if (x.kind.equals(kind)) return x;
        return null;
    }

    static Fix fix(Finding f, Fix.Kind k) {
        for (Fix x : f.fixes) if (x.kind == k) return x;
        return null;
    }

    public static void main(String[] a) throws Exception {
        File tmp = Files.createTempDirectory("qsec-tests").toFile();

        // clean device: no findings at all (own overlay is skipped)
        Fake f = clean();
        check("clean device has no findings", Detector.scan(f, null).isEmpty());
        check("clean device not rooted", !Detector.rooted(f));

        // root / system invasion signs
        Fake r = clean();
        r.files.add("/system/xbin/su");
        r.files.add("/data/adb/magisk");
        r.files.add("/data/adb/ksu");
        r.props.put("ro.secure", "0");
        r.props.put("ro.debuggable", "1");
        r.props.put("ro.build.tags", "test-keys");
        r.props.put("ro.boot.verifiedbootstate", "orange");
        r.props.put("ro.boot.veritymode", "disabled");
        r.text.put("/proc/mounts", "/dev/block/dm-0 / ext4 rw,seclabel 0 0\nmagisk /system/bin tmpfs rw 0 0\n");
        r.selinux = "Permissive";
        r.globals.put("adb_enabled", "1");
        r.apps.add(new DeviceFacts.AppInfo("com.topjohnwu.magisk", "Magisk", false, 10, Collections.<String>emptyList(), false, false));
        List<Finding> rs = Detector.scan(r, null);
        check("rooted detected", Detector.rooted(r));
        check("su binary CRITICAL", has(rs, "su_binary", Severity.CRITICAL));
        check("magisk traces", has(rs, "magisk", Severity.HIGH));
        check("kernelsu traces", has(rs, "kernelsu", Severity.HIGH));
        check("root manager app", has(rs, "root_app", Severity.HIGH));
        check("ro.secure=0 CRITICAL", has(rs, "ro_secure", Severity.CRITICAL));
        check("ro.debuggable HIGH", has(rs, "ro_debuggable", Severity.HIGH));
        check("test-keys MEDIUM", has(rs, "test_keys", Severity.MEDIUM));
        check("bootloader unlocked", has(rs, "bootloader", Severity.HIGH));
        check("verity disabled", has(rs, "verity", Severity.HIGH));
        check("system mounted rw", has(rs, "system_rw", Severity.HIGH));
        check("selinux permissive CRITICAL", has(rs, "selinux", Severity.CRITICAL));
        check("adb enabled", has(rs, "adb", Severity.MEDIUM));
        check("sorted worst first", rs.get(0).severity == Severity.CRITICAL);
        check("every finding explains itself", allExplained(rs));
        check("selinux offers a root fix on rooted device", fix(get(rs, "selinux"), Fix.Kind.ROOT) != null);
        Fake red = clean();
        red.props.put("ro.boot.verifiedbootstate", "red");
        check("verified boot red CRITICAL", has(Detector.scan(red, null), "verified_boot", Severity.CRITICAL));

        // grants vs baseline
        Fake g = clean();
        g.admins.add("org.example.notes/.Admin");
        g.accessibility = "org.example.notes/org.example.notes.Svc";
        Baseline base = Baseline.capture(g, 100);
        File bf = new File(tmp, "hd/baseline.properties");
        base.save(bf);
        Baseline loaded = Baseline.load(bf);
        check("baseline round trip", loaded != null && loaded.admins.equals(base.admins)
                && loaded.apps.equals(base.apps) && loaded.accessibility.equals(base.accessibility) && loaded.created == 100);
        List<Finding> gs = Detector.scan(g, loaded);
        check("known admin MEDIUM", has(gs, "device_admin", Severity.MEDIUM));
        check("known accessibility MEDIUM", has(gs, "accessibility", Severity.MEDIUM));
        check("no root fixes when not rooted", noRootFixes(gs));
        g.admins.add("com.evil.bank/.Admin");
        g.accessibility = "org.example.notes/org.example.notes.Svc:com.evil.bank/com.evil.bank.A11y";
        g.apps.add(new DeviceFacts.AppInfo("com.evil.bank", "Bank Update", false, 200,
                Arrays.asList("android.permission.READ_SMS", "android.permission.RECEIVE_SMS"), true, true));
        g.apps.add(new DeviceFacts.AppInfo("org.example.old", "Old", false, 50,
                Arrays.asList("android.permission.CAMERA"), false, false));
        List<Finding> gs2 = Detector.scan(g, loaded);
        check("new admin HIGH", has(gs2, "device_admin", Severity.HIGH));
        check("new accessibility HIGH", has(gs2, "accessibility", Severity.HIGH));
        check("new overlay MEDIUM", has(gs2, "overlay", Severity.MEDIUM));
        check("new install-unknown HIGH", has(gs2, "install_unknown", Severity.HIGH));
        check("new app with SMS perms MEDIUM", has(gs2, "new_app", Severity.MEDIUM));
        check("app installed before baseline isn't 'new'", !subject(gs2, "new_app", "org.example.old"));
        check("own overlay skipped", !subject(gs2, "overlay", "com.kokannadian.lillith"));
        Finding acc = null;
        for (Finding x : gs2) if (x.kind.equals("accessibility") && x.subject.startsWith("com.evil")) acc = x;
        Fix accLink = acc == null ? null : fix(acc, Fix.Kind.DEEP_LINK);
        check("accessibility deep link", accLink != null && Fix.ACCESSIBILITY.equals(accLink.action));
        Finding ov = get(gs2, "overlay");
        check("overlay deep link carries the package", ov != null && Fix.OVERLAY.equals(fix(ov, Fix.Kind.DEEP_LINK).action)
                && "package:com.evil.bank".equals(fix(ov, Fix.Kind.DEEP_LINK).data));
        Finding iu = get(gs2, "install_unknown");
        check("install-unknown deep link", iu != null && Fix.UNKNOWN_SOURCES.equals(fix(iu, Fix.Kind.DEEP_LINK).action));
        Finding ad = null;
        for (Finding x : gs2) if (x.kind.equals("device_admin") && x.severity == Severity.HIGH) ad = x;
        check("admin offers uninstall link", ad != null && hasAction(ad, Fix.DELETE));
        // a permission gained after the baseline by a known app
        Fake gp = clean();
        Baseline b2 = Baseline.capture(gp, 100);
        gp.apps.set(1, new DeviceFacts.AppInfo("org.example.notes", "Notes", false, 10,
                Arrays.asList("android.permission.RECORD_AUDIO"), false, false));
        check("new sensitive permission", has(Detector.scan(gp, b2), "new_permission", Severity.MEDIUM));

        // root fixes: only on a rooted device, only with a tap token
        g.files.add("/system/xbin/su");
        List<Finding> gr = Detector.scan(g, loaded);
        Finding accR = null;
        for (Finding x : gr) if (x.kind.equals("accessibility") && x.subject.startsWith("com.evil")) accR = x;
        Fix rootFix = fix(accR, Fix.Kind.ROOT);
        check("rooted: accessibility root fix offered", rootFix != null);
        check("root fix removes only that service, resolved from the live list at Run (PR19-1)",
                rootFix.command.equals("settings put secure enabled_accessibility_services {minus:com.evil.bank/com.evil.bank.A11y}")
                        && !rootFix.command.contains("org.example.notes"));
        check("root fix undo is a live-value template, not the scan-time list",
                rootFix.undo.equals("settings put secure enabled_accessibility_services {value}")
                        && RootRemedy.liveQueryOf(rootFix.undo).equals("settings get secure enabled_accessibility_services")
                        && !rootFix.undo.contains("com.evil.bank"));

        FakeRoot fr = new FakeRoot();
        File hd = new File(tmp, "hd");
        RootRemedy rr = new RootRemedy(hd, fr);
        // live value at Run differs from the scan-time list (a service was added in between)
        String liveAcc = "org.example.notes/org.example.notes.Svc:com.evil.bank/com.evil.bank.A11y:com.later/.X";
        String liveQuery = "settings get secure enabled_accessibility_services";
        fr.answers.put(liveQuery, liveAcc);
        RootRemedy.Plan p = RootRemedy.plan(rootFix);
        check("dialog shows the exact command", p.dialogText().contains("$ su -c 'settings put secure enabled_accessibility_services"));
        check("dialog says undo uses the live value, not the scan", p.dialogText().contains("Backup kept first")
                && p.dialogText().contains("live value exactly") && p.dialogText().contains(liveQuery));
        check("no remedy without a confirm token", refused(rr, p, null, true) && fr.ran.isEmpty());
        RootRemedy.Plan other = RootRemedy.plan(Fix.root("x", "setenforce 1", "setenforce 0", "b"));
        check("token for another plan refused", refused(rr, p, RootRemedy.ConfirmToken.fromTap(other), true) && fr.ran.isEmpty());
        check("not rooted refused even with a tap", refused(rr, p, RootRemedy.ConfirmToken.fromTap(p), false) && fr.ran.isEmpty());
        RootRemedy.ConfirmToken tok = RootRemedy.ConfirmToken.fromTap(p);
        rr.apply(p, tok, true);
        String liveMinus = "settings put secure enabled_accessibility_services "
                + Detector.q("org.example.notes/org.example.notes.Svc:com.later/.X");
        check("read the live value, then removed only the target from the LIVE list (PR19-1)",
                fr.ran.equals(Arrays.asList(liveQuery, liveMinus)));
        check("token is single use", refused(rr, p, tok, true) && fr.ran.size() == 2);
        File backup = new File(hd, "backups/" + p.id + ".txt");
        String liveUndo = "settings put secure enabled_accessibility_services " + Detector.q(liveAcc);
        check("backup records the live value, not the scan-time list", backup.isFile()
                && read(backup).contains(liveAcc) && read(backup).contains("undo=" + liveUndo)
                && read(backup).contains("com.later/.X"));
        RootRemedy.Plan undo = rr.planUndoLast();
        check("undo plan restores the live value", undo != null && undo.command.equals(liveUndo));
        check("undo also needs a token", refused(rr, undo, null, true) && fr.ran.size() == 2);
        rr.apply(undo, RootRemedy.ConfirmToken.fromTap(undo), true);
        check("undo ran the live-value command", fr.ran.size() == 3 && fr.ran.get(2).equals(liveUndo));
        check("nothing left to undo", rr.planUndoLast() == null);
        // a fix with no undo (remove admin) leaves nothing to undo
        Fix rm = Fix.root("Remove admin (root)", "dpm remove-active-admin --user 0 com.evil.bank/.Admin", null, "admin was active");
        RootRemedy.Plan rmp = RootRemedy.plan(rm);
        rr.apply(rmp, RootRemedy.ConfirmToken.fromTap(rmp), true);
        check("non-undoable fix leaves no undo", rr.planUndoLast() == null);
        fr.exit = 1;
        RootRemedy.Plan fp = RootRemedy.plan(Fix.root("Disable app (root)", "pm disable-user --user 0 com.evil.bank", "pm enable --user 0 com.evil.bank", "enabled"));
        check("failed command reported", refused(rr, fp, RootRemedy.ConfirmToken.fromTap(fp), true));
        List<String> audit = Files.readAllLines(rr.auditFile().toPath(), StandardCharsets.UTF_8);
        check("audit append-only, one line per attempt", audit.size() == 9);
        check("audit records refused/applied/undone/failed", count(audit, "\trefused\t") == 5
                && count(audit, "\tapplied\t") == 2 && count(audit, "\tundone\t") == 1 && count(audit, "\tfailed\t") == 1);
        check("audit carries the exact command line", audit.get(5).contains("su -c 'settings put secure"));
        check("disable-app root fix offered for the new app", hasCommand(gr, "pm disable-user --user 0 com.evil.bank"));
        check("unsafe package names never reach a command", noUnsafe(gr));

        // ConfirmToken.fromTap is package-private (only the tap dialog / this package)
        try {
            java.lang.reflect.Method m = RootRemedy.ConfirmToken.class.getDeclaredMethod("fromTap", RootRemedy.Plan.class);
            int mod = m.getModifiers();
            check("fromTap is package-private, not public",
                    !java.lang.reflect.Modifier.isPublic(mod)
                            && !java.lang.reflect.Modifier.isPrivate(mod)
                            && !java.lang.reflect.Modifier.isProtected(mod)
                            && java.lang.reflect.Modifier.isStatic(mod));
        } catch (NoSuchMethodException e) {
            check("fromTap is package-private, not public", false);
        }

        // last-10 undo history (newest first); an 11th fix drops the oldest
        {
            FakeRoot frH = new FakeRoot();
            RootRemedy hist = new RootRemedy(new File(tmp, "hist"), frH);
            RootRemedy.Plan firstKept = null;
            for (int i = 1; i <= 11; i++) {
                RootRemedy.Plan hp = RootRemedy.plan(Fix.root("fix-" + i, "settings put global k" + i + " 1",
                        "settings put global k" + i + " 0", "k" + i + " was 0"));
                hist.apply(hp, RootRemedy.ConfirmToken.fromTap(hp), true);
                if (i == 2) firstKept = hist.planUndoLast(); // becomes the oldest kept after 11
            }
            check("history caps at 10", hist.undoCount() == 10);
            RootRemedy.Plan top = hist.planUndoLast();
            check("newest fix is on top of the history", top != null && top.command.equals("settings put global k11 0"));
            List<String> undone = new ArrayList<>();
            for (int i = 0; i < 10; i++) {
                RootRemedy.Plan u = hist.planUndoLast();
                if (u == null) break;
                undone.add(u.command);
                hist.apply(u, RootRemedy.ConfirmToken.fromTap(u), true);
            }
            check("ten undos run newest to oldest kept",
                    undone.size() == 10
                            && undone.get(0).equals("settings put global k11 0")
                            && undone.get(9).equals("settings put global k2 0"));
            check("the dropped first fix cannot be undone", hist.planUndoLast() == null
                    && firstKept != null
                    && refused(hist, firstKept, RootRemedy.ConfirmToken.fromTap(firstKept), true));
        }

        // settings get "null" (unset) becomes settings delete, not put 'null'
        check("formatLiveUndo maps settings null to settings delete",
                RootRemedy.formatLiveUndo("settings get secure enabled_accessibility_services",
                        "settings put secure enabled_accessibility_services {value}",
                        "null").equals("settings delete secure enabled_accessibility_services"));
        boolean junkMulti = false, junkChars = false, junkNullQuoted = false;
        try {
            RootRemedy.formatLiveUndo("settings get secure k", "settings put secure k {value}", "a\nb");
        } catch (IllegalArgumentException e) { junkMulti = true; }
        try {
            RootRemedy.formatLiveUndo("settings get secure k", "settings put secure k {value}", "foo; rm");
        } catch (IllegalArgumentException e) { junkChars = true; }
        try {
            RootRemedy.formatLive("settings get secure k", "null");
        } catch (IllegalArgumentException e) { junkNullQuoted = true; }
        check("formatLiveUndo rejects a multi-line live value", junkMulti);
        check("formatLiveUndo rejects unsafe settings characters", junkChars);
        check("formatLive does not quote settings null as a value", junkNullQuoted);

        {
            FakeRoot frN = new FakeRoot();
            frN.answers.put("settings get secure enabled_accessibility_services", "null");
            RootRemedy rrN = new RootRemedy(new File(tmp, "null-live"), frN);
            RootRemedy.Plan pn = RootRemedy.plan(rootFix);
            // live list unset: the service is already off, so nothing is written (PR19-1)
            check("live get null: service already off, fix refused after only the live read",
                    refused(rrN, pn, RootRemedy.ConfirmToken.fromTap(pn), true) && rrN.planUndoLast() == null
                            && frN.ran.equals(Collections.singletonList("settings get secure enabled_accessibility_services")));
        }
        {
            FakeRoot frJ = new FakeRoot();
            frJ.answers.put("settings get secure enabled_accessibility_services", "good\nbad");
            RootRemedy rrJ = new RootRemedy(new File(tmp, "junk-live"), frJ);
            RootRemedy.Plan pj = RootRemedy.plan(rootFix);
            check("apply refuses a multi-line live value and does not run the fix",
                    refused(rrJ, pj, RootRemedy.ConfirmToken.fromTap(pj), true)
                            && frJ.ran.equals(Collections.singletonList("settings get secure enabled_accessibility_services"))
                            && rrJ.planUndoLast() == null);
            // audit the refusal
            List<String> ja = Files.readAllLines(rrJ.auditFile().toPath(), StandardCharsets.UTF_8);
            check("refused junk live value is audited as failed", !ja.isEmpty() && ja.get(0).contains("\tfailed\t"));
        }

        // PR19-1: a service the user turned off after the scan stays off
        {
            FakeRoot frS = new FakeRoot();
            frS.answers.put("settings get secure enabled_accessibility_services",
                    "com.evil.bank/com.evil.bank.A11y:org.example.notes/org.example.notes.Svc");
            Fix stale = Fix.root("Turn off (root)",
                    "settings put secure enabled_accessibility_services {minus:com.evil.bank/com.evil.bank.A11y}",
                    "settings put secure enabled_accessibility_services {value}", "x");
            RootRemedy rrS = new RootRemedy(new File(tmp, "stale-live"), frS);
            RootRemedy.Plan ps = RootRemedy.plan(stale);
            rrS.apply(ps, RootRemedy.ConfirmToken.fromTap(ps), true);
            check("live minus target: other live services kept, nothing from scan re-added",
                    frS.ran.get(1).equals("settings put secure enabled_accessibility_services 'org.example.notes/org.example.notes.Svc'"));
            check("resolveMinus refuses when target already gone", throwsIAE(() -> RootRemedy.resolveMinus(stale.command,
                    "settings get secure enabled_accessibility_services", "com.b/.B:com.c/.C")));
            check("resolveMinus refuses an unsafe live list", throwsIAE(() -> RootRemedy.resolveMinus(stale.command,
                    "settings get secure enabled_accessibility_services", "com.evil.bank/com.evil.bank.A11y;reboot")));
            check("resolveMinus refuses a non-accessibility command", throwsIAE(() -> RootRemedy.resolveMinus(
                    "settings put global adb_enabled {minus:x}", "settings get global adb_enabled", "x")));
            check("removing the only service writes an empty list", RootRemedy.resolveMinus(stale.command,
                    "settings get secure enabled_accessibility_services", "com.evil.bank/com.evil.bank.A11y")
                    .equals("settings put secure enabled_accessibility_services ''"));
        }
        // PR19-3: undos that lower security carry a clear warning
        check("setenforce 0 undo warns", RootRemedy.downgradeWarning("setenforce 0") != null);
        check("adb on undo warns", RootRemedy.downgradeWarning("settings put global adb_enabled 1") != null);
        check("re-enabling an accessibility service warns",
                RootRemedy.downgradeWarning("settings put secure enabled_accessibility_services 'com.evil/.A'") != null);
        check("appops allow undo warns", RootRemedy.downgradeWarning("appops set com.x SYSTEM_ALERT_WINDOW allow") != null);
        check("raising security does not warn", RootRemedy.downgradeWarning("setenforce 1") == null
                && RootRemedy.downgradeWarning("settings put global adb_enabled 0") == null);
        {
            RootRemedy.Plan wu = new RootRemedy.Plan("Undo: x", "setenforce 0", null, null, true);
            RootRemedy.Plan wf = new RootRemedy.Plan("x", "setenforce 1", "setenforce 0", "b", false);
            check("undo dialog leads with the LOWERS SECURITY warning", wu.dialogText().startsWith("WARNING — LOWERS SECURITY"));
            check("forward fix dialog has no downgrade warning", !wf.dialogText().contains("LOWERS SECURITY"));
        }
        // PR19-5: more hidden characters refused
        for (char c : new char[] {0x85, 0x2028, 0x2029, 0x61c, 0xad, 0x180e}) {
            check("hidden char U+" + Integer.toHexString(c) + " refused", RootRemedy.hasHiddenChars("setenforce" + c + "1"));
        }
        check("plain ASCII command not flagged", !RootRemedy.hasHiddenChars("settings put global adb_enabled 0"));

        // PR19-7: no secure lock screen -> root actions refused with a set-up message
        check("no lock screen: root action refused", RootRemedy.lockScreenRefusal(false) != null
                && RootRemedy.lockScreenRefusal(false).contains("screen lock")
                && RootRemedy.lockScreenRefusal(false).contains("Scanning still works"));
        check("secure lock screen: proceeds to the credential prompt", RootRemedy.lockScreenRefusal(true) == null);

        // settings target whitelist: ns in {system,secure,global}, key [a-z0-9_]+
        check("valid settings target accepted", RootRemedy.badSettingsTarget("settings put global adb_enabled 0") == null);
        check("bad namespace refused", RootRemedy.badSettingsTarget("settings get evil adb_enabled") != null);
        check("bad key refused", RootRemedy.badSettingsTarget("settings delete secure Bad-Key") != null);
        {
            FakeRoot frB = new FakeRoot();
            RootRemedy rrB = new RootRemedy(new File(tmp, "badns"), frB);
            RootRemedy.Plan pb = RootRemedy.plan(Fix.root("x", "settings put evil k 1", "settings put evil k {value}", "b"));
            check("bad settings target refuses before running and is audited",
                    refused(rrB, pb, RootRemedy.ConfirmToken.fromTap(pb), true) && frB.ran.isEmpty()
                            && read(rrB.auditFile()).contains("\trefused\t"));
        }
        // commas allowed in live values; spaces and quotes still refused
        check("commas allowed in live settings value",
                RootRemedy.formatLiveUndo("settings get secure k", "settings put secure k {value}", "a/.B,c/.D")
                        .equals("settings put secure k 'a/.B,c/.D'"));
        boolean sp = false, qt = false;
        try { RootRemedy.formatLiveUndo("settings get secure k", "settings put secure k {value}", "a b"); } catch (IllegalArgumentException e) { sp = true; }
        try { RootRemedy.formatLiveUndo("settings get secure k", "settings put secure k {value}", "a'b"); } catch (IllegalArgumentException e) { qt = true; }
        check("spaces and quotes still refused in live values", sp && qt);

        System.out.println("QsecTests: " + checks + " checks");
        if (fails > 0) {
            System.err.println("FAIL: " + fails + " assertion(s)");
            System.exit(1);
        }
        System.out.println("QsecTests: all passed");
    }

    static boolean allExplained(List<Finding> l) {
        for (Finding x : l) if (x.explain.length() < 40 || x.fixes.isEmpty()) return false;
        return true;
    }

    static boolean noRootFixes(List<Finding> l) {
        for (Finding x : l) if (fix(x, Fix.Kind.ROOT) != null) return false;
        return true;
    }

    static boolean subject(List<Finding> l, String kind, String s) {
        for (Finding x : l) if (x.kind.equals(kind) && x.subject.equals(s)) return true;
        return false;
    }

    static boolean hasAction(Finding f, String action) {
        for (Fix x : f.fixes) if (action.equals(x.action)) return true;
        return false;
    }

    static boolean hasCommand(List<Finding> l, String c) {
        for (Finding f : l) for (Fix x : f.fixes) if (c.equals(x.command)) return true;
        return false;
    }

    static boolean noUnsafe(List<Finding> l) {
        for (Finding f : l) for (Fix x : f.fixes) if (x.command != null && (x.command.contains(";") || x.command.contains("&&") || x.command.contains("`"))) return false;
        return true;
    }

    static boolean throwsIAE(Runnable r) {
        try {
            r.run();
            return false;
        } catch (IllegalArgumentException e) {
            return true;
        }
    }

    static boolean refused(RootRemedy rr, RootRemedy.Plan p, RootRemedy.ConfirmToken t, boolean rooted) {
        try {
            rr.apply(p, t, rooted);
            return false;
        } catch (RootRemedy.RemedyException e) {
            return true;
        }
    }

    static int count(List<String> l, String s) {
        int n = 0;
        for (String x : l) if (x.contains(s)) n++;
        return n;
    }

    static String read(File f) throws IOException {
        return new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8);
    }

    static void check(String name, boolean ok) {
        checks++;
        if (ok) {
            System.out.println("  ok   " + name);
        } else {
            System.out.println("  FAIL " + name);
            fails++;
        }
    }
}
