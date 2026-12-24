package com.kokannadian.lillith.swarm;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * Android file, app and Termux access (X11): the gate every action goes through.
 *
 * - One master switch, OFF by default, plus separate switches for files, opening apps and Termux.
 * - Every action is only PROPOSED first: a card is opened (the swarm's {@link SwarmApprovals}:
 *   bound to the exact action, fresh nonce, single use) that shows exactly what will happen.
 *   Only {@link #approve} with that card's id and binding runs it, once. Model / swarm output may
 *   call {@link #propose} only; it has no way to approve.
 * - Every step is written to the swarm audit log first; if that fails nothing runs (fail closed).
 * - Stop all blocks new proposals and cancels pending cards until "Allow actions again".
 * - Files: only inside folders the user picked with the system folder picker; paths are relative
 *   and may not escape ({@link #cleanPath}).
 *
 * Pure Java (no android.*), so it runs in the JVM tests; the Android glue is {@link
 * com.kokannadian.lillith.DeviceAccessActivity} and {@link com.kokannadian.lillith.DeviceAccessHost}.
 */
public final class DeviceAccess {
    public enum Area { FILES, APPS, TERMUX }

    /** Saved switches and picked folders. */
    public interface Settings {
        boolean get(String key, boolean def);
        void set(String key, boolean v);
        /** Persisted tree URIs of the folders picked with the system picker. */
        List<String> trees();
    }

    /** Does the work after an approval. Implemented by the Android glue (or a fake in tests). */
    public interface Backend {
        List<String> list(String tree, String rel) throws Exception;
        String read(String tree, String rel) throws Exception;
        boolean exists(String tree, String rel) throws Exception;
        void write(String tree, String rel, String content, boolean overwrite) throws Exception;
        void delete(String tree, String rel) throws Exception;
        /** "label\tpackage" for each launchable app. */
        List<String> apps() throws Exception;
        void openApp(String pkg) throws Exception;
        /** null when Termux can be used, else a plain reason. */
        String termuxProblem();
        void termux(String command, String workdir) throws Exception;
    }

    public static final String KEY_MASTER = "device_access_master";
    public static final String KEY_FILES = "device_access_files";
    public static final String KEY_APPS = "device_access_apps";
    public static final String KEY_TERMUX = "device_access_termux";
    static final long CARD_TIMEOUT_MS = 5 * 60 * 1000L;
    public static final int MAX_READ = 64 * 1024;
    public static final int MAX_WRITE = 256 * 1024;

    /** One proposed action, exactly as shown on its card. */
    public static final class Action {
        public final String kind; // list, read, create, overwrite, delete, apps, open, termux
        public final Area area;
        public final String tree; // picked folder (files)
        public final String target; // relative path, package or command
        public final String content; // new content, or Termux working folder
        Action(String kind, Area area, String tree, String target, String content) {
            this.kind = kind;
            this.area = area;
            this.tree = tree;
            this.target = target;
            this.content = content;
        }

        /** The exact text on the approval card. */
        public String describe() {
            switch (kind) {
                case "list": return "List files in " + where();
                case "read": return "Read file " + where();
                case "create": return "Create new file " + where() + " with this content:\n" + content;
                case "overwrite": return "Overwrite file " + where() + " with this content:\n" + content;
                case "delete": return "DELETE file " + where() + " (cannot be undone)";
                case "apps": return "List the apps installed on this phone";
                case "open": return "Open the app " + target;
                case "termux": return "Run in Termux:\n" + target + "\nWorking folder: " + content;
                default: return kind + " " + target;
            }
        }

        String where() {
            return (target.isEmpty() ? "(folder itself)" : target) + " in picked folder " + tree;
        }

        String bindContent() {
            return tree + "\u0000" + (content == null ? "" : content);
        }
    }

    /** A card to show: id and binding must come back with the tap. */
    public static final class Card {
        public final String id, binding, text;
        Card(String id, String binding, String text) {
            this.id = id;
            this.binding = binding;
            this.text = text;
        }
    }

    public static final class Refused extends Exception {
        public Refused(String m) { super(m); }
    }

    private final Settings settings;
    private final Backend backend;
    private final SwarmAudit audit;
    private final SwarmApprovals approvals = new SwarmApprovals(CARD_TIMEOUT_MS);
    private final java.util.Map<String, Action> pending = new java.util.LinkedHashMap<>();
    private final List<String> log = new ArrayList<>();
    private boolean stopped;

    public DeviceAccess(File auditFile, Settings settings, Backend backend) {
        this.audit = new SwarmAudit(auditFile);
        this.settings = settings;
        this.backend = backend;
    }

    // ---------- switches ----------

    public synchronized boolean master() { return settings.get(KEY_MASTER, false); }

    public synchronized boolean on(Area a) {
        if (!master()) return false;
        switch (a) {
            case FILES: return settings.get(KEY_FILES, false);
            case APPS: return settings.get(KEY_APPS, false);
            default: return settings.get(KEY_TERMUX, false);
        }
    }

    /** Changes a switch. Turning anything off drops pending cards. Returns false if not audited. */
    public synchronized boolean setSwitch(String key, boolean v) {
        if (!audit.log("access-switch", key + "=" + v)) return false;
        settings.set(key, v);
        if (!v) dropAll();
        return true;
    }

    public synchronized boolean stopped() { return stopped; }

    /** Stop all: blocks new actions and cancels every pending card. */
    public synchronized void stopAll() {
        stopped = true;
        dropAll();
        audit.log("access-stop", "stop all: pending actions cancelled, new ones blocked");
        addLog("Stop all: pending actions cancelled; new actions are blocked.");
    }

    public synchronized boolean allowAgain() {
        if (!audit.log("access-allow", "actions allowed again after stop all")) return false;
        stopped = false;
        addLog("Actions allowed again.");
        return true;
    }

    private void dropAll() {
        approvals.closeAll();
        pending.clear();
    }

    private void addLog(String s) {
        log.add(s);
        if (log.size() > 200) log.remove(0);
    }

    public synchronized String logText() {
        StringBuilder sb = new StringBuilder();
        for (String s : log) sb.append(s).append('\n');
        return sb.toString();
    }

    public synchronized Card pendingCard() {
        SwarmApprovals.Card c = approvals.pending();
        if (c == null) return null;
        Action a = pending.get(c.id);
        return a == null ? null : new Card(c.id, c.binding, a.describe());
    }

    // ---------- paths ----------

    /** A relative path inside a picked folder; "", "..", absolute, links-ish or control chars refused. */
    public static String cleanPath(String rel, boolean allowRoot) throws Refused {
        if (rel == null) throw new Refused("no path");
        String p = rel.trim();
        if (p.startsWith("/") || p.contains("\\") || p.contains(":")) throw new Refused("path must be relative to the picked folder");
        for (int i = 0; i < p.length(); i++) if (p.charAt(i) < 0x20) throw new Refused("control character in path");
        List<String> out = new ArrayList<>();
        for (String seg : p.split("/")) {
            if (seg.isEmpty() || seg.equals(".")) continue;
            if (seg.equals("..")) throw new Refused("path escapes the picked folder (..)");
            out.add(seg);
        }
        if (out.isEmpty() && !allowRoot) throw new Refused("name a file");
        return String.join("/", out);
    }

    // ---------- propose ----------

    private synchronized Card propose(Action a) throws Refused {
        if (stopped) throw new Refused("Stop all is on: actions are blocked until you allow them again.");
        if (!master()) throw new Refused("Device access is off. Turn it on in Device access first.");
        if (!on(a.area)) throw new Refused(a.area.name().toLowerCase() + " access is off.");
        if (a.area == Area.FILES && !settings.trees().contains(a.tree)) throw new Refused("that folder was not picked with the folder picker");
        if (!audit.log("access-proposed", a.kind + " " + a.target)) throw new Refused("audit log couldn't be written; nothing proposed");
        SwarmApprovals.Card c = approvals.open(a.kind, a.target, a.bindContent(), null, System.currentTimeMillis());
        pending.put(c.id, a);
        addLog("Asks for OK: " + a.describe().replace('\n', ' '));
        return new Card(c.id, c.binding, a.describe());
    }

    String tree0() { List<String> t = settings.trees(); return t.isEmpty() ? "" : t.get(0); }

    public Card proposeList(String tree, String rel) throws Refused {
        return propose(new Action("list", Area.FILES, tree, cleanPath(rel, true), null));
    }
    public Card proposeRead(String tree, String rel) throws Refused {
        return propose(new Action("read", Area.FILES, tree, cleanPath(rel, false), null));
    }
    public Card proposeWrite(String tree, String rel, String content, boolean overwrite) throws Refused {
        if (content == null) content = "";
        if (content.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > MAX_WRITE) throw new Refused("content too big");
        return propose(new Action(overwrite ? "overwrite" : "create", Area.FILES, tree, cleanPath(rel, false), content));
    }
    public Card proposeDelete(String tree, String rel) throws Refused {
        return propose(new Action("delete", Area.FILES, tree, cleanPath(rel, false), null));
    }
    public Card proposeApps() throws Refused {
        return propose(new Action("apps", Area.APPS, "", "", null));
    }
    public Card proposeOpen(String pkg) throws Refused {
        if (pkg == null || !pkg.matches("[A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z0-9_]+)+")) throw new Refused("not a package name");
        return propose(new Action("open", Area.APPS, "", pkg, null));
    }
    public Card proposeTermux(String command, String workdir) throws Refused {
        if (command == null || command.trim().isEmpty()) throw new Refused("type a command");
        if (command.length() > 2000) throw new Refused("command too long");
        String wd = workdir == null || workdir.trim().isEmpty() ? "/data/data/com.termux/files/home" : workdir.trim();
        if (!wd.startsWith("/data/data/com.termux/files/")) throw new Refused("working folder must be inside Termux (/data/data/com.termux/files/...)");
        if (wd.contains("/../") || wd.endsWith("/..")) throw new Refused("working folder escapes Termux (..)");
        return propose(new Action("termux", Area.TERMUX, "", command, wd));
    }

    // ---------- answer ----------

    /** The user's tap on No. */
    public synchronized boolean deny(String id, String binding) {
        SwarmApprovals.Answer a = approvals.answer(id, binding, false, System.currentTimeMillis());
        if (a == SwarmApprovals.Answer.UNKNOWN && approvals.get(id) != null) return false;
        Action act = pending.remove(id);
        if (a != SwarmApprovals.Answer.DENIED || act == null) return false;
        audit.log("access-refused", act.kind + " " + act.target + " (you said no)");
        addLog("Not approved: " + act.kind + " " + act.target);
        return true;
    }

    /**
     * The user's tap on Yes for exactly this card. Runs the bound action once and returns the
     * result text. Anything else (wrong binding, reused card, stop, switched off, audit failure)
     * runs nothing.
     */
    public String approve(String id, String binding) {
        Action a;
        synchronized (this) {
            SwarmApprovals.Answer ans = approvals.answer(id, binding, true, System.currentTimeMillis());
            // A wrong binding leaves the card open (and still approvable by the right tap).
            if (ans == SwarmApprovals.Answer.UNKNOWN && approvals.get(id) != null) {
                addLog("Approval refused (wrong binding); nothing done.");
                return "Not done: that approval is not valid (wrong card).";
            }
            a = pending.remove(id);
            if (ans != SwarmApprovals.Answer.APPROVED || a == null) {
                addLog("Approval refused (not this card, already used, or expired); nothing done.");
                return "Not done: that approval is not valid (wrong card, already used, or expired).";
            }
            if (stopped) return "Not done: Stop all is on.";
            if (!on(a.area)) return "Not done: access is switched off.";
            if (a.area == Area.FILES && !settings.trees().contains(a.tree)) return "Not done: that folder is no longer picked.";
            if (!audit.log("access-approved", a.kind + " " + a.target + " binding=" + SwarmApprovals.sha256(binding).substring(0, 16))) {
                addLog("Audit log couldn't be written; nothing done.");
                return "Not done: audit log couldn't be written.";
            }
        }
        try {
            String r = run(a);
            synchronized (this) { addLog("Done: " + a.kind + " " + a.target); }
            return r;
        } catch (Exception e) {
            synchronized (this) {
                audit.log("access-failed", a.kind + " " + a.target + ": " + e.getMessage());
                addLog("Failed: " + a.kind + " " + a.target + ": " + e.getMessage());
            }
            return "Not done: " + e.getMessage();
        }
    }

    private String run(Action a) throws Exception {
        switch (a.kind) {
            case "list": {
                List<String> l = backend.list(a.tree, a.target);
                return l.isEmpty() ? "(empty)" : String.join("\n", l);
            }
            case "read": {
                String s = backend.read(a.tree, a.target);
                return s.length() > MAX_READ ? s.substring(0, MAX_READ) + "\n...[cut]" : s;
            }
            case "create":
            case "overwrite": {
                boolean ex = backend.exists(a.tree, a.target);
                if (a.kind.equals("create") && ex) throw new Refused("the file exists now; ask to overwrite instead");
                if (a.kind.equals("overwrite") && !ex) throw new Refused("the file no longer exists");
                if (!audit.log("access-" + a.kind, a.target)) throw new Refused("audit log couldn't be written");
                backend.write(a.tree, a.target, a.content, a.kind.equals("overwrite"));
                return (a.kind.equals("create") ? "Created " : "Overwrote ") + a.target;
            }
            case "delete": {
                if (!audit.log("access-delete", a.target)) throw new Refused("audit log couldn't be written");
                backend.delete(a.tree, a.target);
                return "Deleted " + a.target;
            }
            case "apps":
                return String.join("\n", backend.apps());
            case "open": {
                if (!audit.log("access-open", a.target)) throw new Refused("audit log couldn't be written");
                backend.openApp(a.target);
                return "Opened " + a.target;
            }
            case "termux": {
                String p = backend.termuxProblem();
                if (p != null) throw new Refused(p);
                if (!audit.log("access-termux", a.target + " in " + a.content)) throw new Refused("audit log couldn't be written");
                backend.termux(a.target, a.content);
                return "Sent to Termux: " + a.target;
            }
            default:
                throw new Refused("unknown action");
        }
    }
}
