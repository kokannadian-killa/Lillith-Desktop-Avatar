package com.kokannadian.lillith.swarm;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** JVM tests for Android device access (files, apps, Termux): switches, approvals, stop, audit, paths. */
public final class DeviceAccessTests {
    static int passed, failed;

    static DeviceAccess[] h = new DeviceAccess[1];
    static void check(boolean ok, String what) {
        if (ok) passed++;
        else { failed++; System.out.println("FAIL: " + what); }
    }

    static final class S implements DeviceAccess.Settings {
        final Map<String, Boolean> m = new HashMap<>();
        final List<String> trees = new ArrayList<>();
        public boolean get(String k, boolean d) { Boolean b = m.get(k); return b == null ? d : b; }
        public void set(String k, boolean v) { m.put(k, v); }
        public List<String> trees() { return trees; }
    }

    static final class B implements DeviceAccess.Backend {
        final Map<String, String> files = new HashMap<>();
        final List<String> ran = new ArrayList<>();
        String termuxProblem;
        public List<String> list(String t, String r) { ran.add("list " + r); return new ArrayList<>(files.keySet()); }
        public String read(String t, String r) throws Exception { ran.add("read " + r); if (!files.containsKey(r)) throw new Exception("missing"); return files.get(r); }
        public boolean exists(String t, String r) { return files.containsKey(r); }
        public void write(String t, String r, String c, boolean o) { ran.add("write " + r); files.put(r, c); }
        public void delete(String t, String r) { ran.add("delete " + r); files.remove(r); }
        public List<String> apps() { ran.add("apps"); List<String> l = new ArrayList<>(); l.add("Termux  (com.termux)"); return l; }
        public void openApp(String p) { ran.add("open " + p); }
        public String termuxProblem() { return termuxProblem; }
        public void termux(String c, String w) { ran.add("termux " + c + " @ " + w); }
    }

    static final String TREE = "content://com.android.externalstorage.documents/tree/primary%3ADocs";

    static File dir(String n) throws Exception { return Files.createTempDirectory("devacc-" + n).toFile(); }

    static DeviceAccess all(File d, S s, B b) {
        DeviceAccess a = new DeviceAccess(new File(d, "audit.log"), s, b);
        h[0] = a;
        s.trees.add(TREE);
        a.setSwitch(DeviceAccess.KEY_MASTER, true);
        a.setSwitch(DeviceAccess.KEY_FILES, true);
        a.setSwitch(DeviceAccess.KEY_APPS, true);
        a.setSwitch(DeviceAccess.KEY_TERMUX, true);
        return a;
    }

    static String refused(Throwing r) {
        try { r.run(); return null; } catch (DeviceAccess.Refused e) { return e.getMessage(); } catch (Exception e) { return "other: " + e; }
    }
    interface Throwing { void run() throws Exception; }

    public static void main(String[] args) throws Exception {
        // Off by default
        S s = new S(); B b = new B();
        DeviceAccess a = new DeviceAccess(new File(dir("off"), "audit.log"), s, b);
        h[0] = a;
        s.trees.add(TREE);
        check(!a.master() && !a.on(DeviceAccess.Area.FILES) && !a.on(DeviceAccess.Area.APPS) && !a.on(DeviceAccess.Area.TERMUX), "all switches off by default");
        check(refused(() -> h[0].proposeList(TREE, "")) != null, "list refused while off");
        check(refused(() -> h[0].proposeApps()) != null, "apps refused while off");
        check(refused(() -> h[0].proposeTermux("ls", null)) != null, "termux refused while off");
        a.setSwitch(DeviceAccess.KEY_FILES, true);
        check(!a.on(DeviceAccess.Area.FILES), "a sub switch does nothing while master is off");
        check(refused(() -> h[0].proposeRead(TREE, "x")) != null, "read refused while master off");
        a.setSwitch(DeviceAccess.KEY_MASTER, true);
        check(a.on(DeviceAccess.Area.FILES) && !a.on(DeviceAccess.Area.APPS) && !a.on(DeviceAccess.Area.TERMUX), "sub switches are separate");
        check(refused(() -> h[0].proposeApps()) != null, "apps refused while apps switch off");
        check(b.ran.isEmpty(), "nothing ran while off");

        // Approval binding and single use
        s = new S(); b = new B();
        a = all(dir("bind"), s, b);
        h[0] = a;
        DeviceAccess.Card c1 = a.proposeWrite(TREE, "notes/a.txt", "hello", false);
        check(c1.text.contains("Create new file notes/a.txt") && c1.text.contains("hello"), "card shows exact file and content");
        check(b.ran.isEmpty(), "nothing written before approval");
        check(a.approve(c1.id, "wrong").startsWith("Not done"), "wrong binding refused");
        check(b.ran.isEmpty(), "wrong binding wrote nothing");
        check(a.pendingCard() != null, "card stays open after a wrong binding");
        DeviceAccess.Card c2 = a.proposeDelete(TREE, "notes/b.txt");
        check(c2.text.contains("DELETE file notes/b.txt"), "delete card names the file");
        check(a.approve(c2.id, c1.binding).startsWith("Not done"), "binding of another card refused");
        check(a.approve(c1.id, c1.binding).startsWith("Created"), "right tap creates");
        check("hello".equals(b.files.get("notes/a.txt")), "content written");
        check(a.approve(c1.id, c1.binding).startsWith("Not done"), "approval is single use");
        int writes = 0; for (String r : b.ran) if (r.startsWith("write")) writes++;
        check(writes == 1, "written once");
        String r2 = a.approve(c2.id, c2.binding); check(!r2.contains("not valid"), "second card approved on its own: " + r2);
        // deny
        DeviceAccess.Card c3 = a.proposeDelete(TREE, "notes/a.txt");
        check(a.deny(c3.id, c3.binding), "deny accepted");
        check(b.files.containsKey("notes/a.txt"), "denied delete kept the file");
        check(a.approve(c3.id, c3.binding).startsWith("Not done"), "denied card can't be approved later");

        // Folder not picked
        check(refused(() -> h[0].proposeList("content://other/tree/x", "")) != null, "folder not picked refused");

        // Path escapes
        String[] bad = {"../x", "a/../../x", "/etc/passwd", "a/..", "..", "a\\b", "a\u0000b", "content://x", ""};
        for (String bad1 : bad) {
            final String p = bad1.replace("\\u0000", "\u0000");
            check(refused(() -> h[0].proposeRead(TREE, p)) != null, "path refused: " + p.replace("\u0000", "<nul>"));
            check(refused(() -> h[0].proposeDelete(TREE, p)) != null, "delete path refused: " + p.replace("\u0000", "<nul>"));
        }
        check(DeviceAccess.cleanPath("./notes//a.txt", false).equals("notes/a.txt"), "clean path normalizes . and //");
        check(refused(() -> h[0].proposeTermux("ls", "/sdcard")) != null, "termux workdir outside Termux refused");
        check(refused(() -> h[0].proposeTermux("ls", "/data/data/com.termux/files/home/../../x")) != null, "termux workdir .. refused");
        DeviceAccess.Card ct = a.proposeTermux("pkg install git", null);
        check(ct.text.contains("pkg install git") && ct.text.contains("Working folder: /data/data/com.termux/files/home"), "termux card shows exact command and folder");
        b.termuxProblem = "Termux is not installed.";
        check(a.approve(ct.id, ct.binding).equals("Not done: Termux is not installed."), "missing Termux reported plainly");
        b.termuxProblem = null;
        DeviceAccess.Card ct2 = a.proposeTermux("echo hi", "/data/data/com.termux/files/home/p");
        check(a.approve(ct2.id, ct2.binding).startsWith("Sent to Termux"), "termux runs after approval");
        check(b.ran.contains("termux echo hi @ /data/data/com.termux/files/home/p"), "termux got exact command and folder");

        // Apps
        DeviceAccess.Card ca = a.proposeOpen("com.termux");
        check(ca.text.equals("Open the app com.termux"), "open card names the app");
        check(refused(() -> h[0].proposeOpen("bad name; rm")) != null, "bad package refused");
        a.approve(ca.id, ca.binding);
        check(b.ran.contains("open com.termux"), "app opened after approval");

        // Stop all
        DeviceAccess.Card cs = a.proposeDelete(TREE, "notes/a.txt");
        a.stopAll();
        check(a.pendingCard() == null, "stop all cancels pending card");
        check(a.approve(cs.id, cs.binding).startsWith("Not done"), "stopped card can't be approved");
        check(b.files.containsKey("notes/a.txt"), "stopped delete kept the file");
        check(refused(() -> h[0].proposeApps()) != null, "stop all blocks new proposals");
        a.allowAgain();
        check(refused(() -> h[0].proposeApps()) == null, "allowed again");

        // Switch off drops pending
        DeviceAccess.Card co = a.proposeApps();
        a.setSwitch(DeviceAccess.KEY_MASTER, false);
        check(a.approve(co.id, co.binding).startsWith("Not done"), "switching off invalidates pending card");

        // Audit failure fails closed
        File ad = dir("audit");
        s = new S(); b = new B();
        a = all(ad, s, b);
        h[0] = a;
        DeviceAccess.Card cf = a.proposeWrite(TREE, "z.txt", "z", false);
        File audit = new File(ad, "audit.log");
        audit.delete();
        check(audit.mkdir(), "audit path replaced by a folder");
        check(a.approve(cf.id, cf.binding).startsWith("Not done"), "approval refused when audit can't be written");
        check(!b.files.containsKey("z.txt"), "audit failure wrote nothing");

        System.out.println("device access tests: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}
