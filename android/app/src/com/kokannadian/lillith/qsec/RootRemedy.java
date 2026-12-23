package com.kokannadian.lillith.qsec;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Optional root-tier remedies. A remedy runs only when
 * <ol>
 *   <li>the device is rooted (su / Magisk / KernelSU present), and</li>
 *   <li>you tapped Run on the dialog that showed the exact command — that tap
 *       is the only thing that makes a {@link ConfirmToken}, bound to the
 *       plan's fingerprint and good for one use.</li>
 * </ol>
 * Before running, the previous value and the undo command are written to
 * {@code backups/<id>.txt}; every attempt (refused, applied, failed, undone)
 * is appended to {@code audit.log}, which is never rewritten. The last
 * ten applied remedies can be undone (newest first), each again with a
 * tap on its own dialog. Accessibility and appops undos restore the value
 * read via {@code su} at Run time, not a scan-time guess (including
 * {@code default}). Nothing is uninstalled or deleted here.
 */
public final class RootRemedy {
    /** Runs one command as root. */
    public interface RootRunner {
        /** Exit code and stdout of {@code su -c <command>} (stderr is not mixed in). */
        Result run(String command) throws IOException;
    }

    /** Command result. */
    public static final class Result {
        public final int exit;
        public final String out;

        public Result(int exit, String out) {
            this.exit = exit;
            this.out = out;
        }
    }

    /** Thrown when a remedy doesn't run. */
    public static final class RemedyException extends Exception {
        public RemedyException(String m) {
            super(m);
        }
    }

    /** A fix laid out for the dialog. */
    public static final class Plan {
        public final String id;
        public final String label;
        public final String command;
        public final String undo;
        public final String backup;
        /** Command that reads the live previous value at Run time, or null. */
        public final String liveQuery;
        /** SHA-256 over every field of the plan (hex). */
        public final String fingerprint;
        final boolean isUndo;

        Plan(String label, String command, String undo, String backup, boolean isUndo) {
            this(label, command, undo, backup, null, isUndo);
        }

        Plan(String label, String command, String undo, String backup, String liveQuery, boolean isUndo) {
            this.label = label;
            this.command = command;
            this.undo = undo;
            this.backup = backup;
            this.liveQuery = liveQuery;
            this.isUndo = isUndo;
            this.fingerprint = fingerprintOf(label, command, undo, backup, liveQuery, isUndo);
            this.id = "rr-" + fingerprint.substring(0, 12);
        }

        /** The exact command line run (shown on the dialog). */
        public String commandLine() {
            return "su -c " + Detector.q(command);
        }

        /** Dialog text: exact command, backup, undo. */
        public String dialogText() {
            String backupLine;
            String undoLine;
            if (liveQuery != null && !liveQuery.isEmpty()) {
                backupLine = "Backup kept first: the current value is read when you tap Run via su -c "
                        + Detector.q(liveQuery)
                        + " and recorded exactly (including default).";
                undoLine = "Undo: will restore that live value exactly, not the value from the last scan.";
            } else {
                backupLine = "Backup kept first: " + (backup == null ? "(none)" : backup);
                undoLine = "Undo: " + (undo == null ? "not possible for this action" : "su -c " + Detector.q(undo));
            }
            String warn = isUndo ? downgradeWarning(command) : null;
            String minus = command != null && command.contains(MINUS)
                    ? "\n\nThe list is read live when you tap Run, and only this one service is removed from it." : "";
            return (warn == null ? "" : "WARNING — LOWERS SECURITY: " + warn + "\n\n")
                    + "REAL ROOT COMMAND — review carefully\n\n$ " + commandLine() + minus
                    + "\n\n" + backupLine + "\n" + undoLine;
        }
    }

    /** How long a tap on Run stays valid. */
    static final long TOKEN_TTL_MS = 120_000;

    static long clockMs() {
        return System.currentTimeMillis();
    }

    /** Placeholder in an undo template, replaced with the live value at Run time. */
    static final String VALUE = "{value}";
    /** Command placeholder {@code {minus:<service>}}: at Run, the live accessibility list without that service. */
    static final String MINUS = "{minus:";
    static final String ACC_PUT = "settings put secure enabled_accessibility_services ";
    static final String ACC_GET = "settings get secure enabled_accessibility_services";

    /** How many applied root fixes can be undone (newest first). */
    public static final int UNDO_HISTORY = 10;

    /** SHA-256 of every field, length-prefixed so fields can't run into each other. */
    static String fingerprintOf(String label, String command, String undo, String backup, boolean isUndo) {
        return fingerprintOf(label, command, undo, backup, null, isUndo);
    }

    static String fingerprintOf(String label, String command, String undo, String backup, String liveQuery, boolean isUndo) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            String[] parts = {isUndo ? "undo" : "apply", label, command, undo, backup, liveQuery};
            for (String x : parts) {
                byte[] b = x == null ? null : x.getBytes(StandardCharsets.UTF_8);
                md.update((b == null ? "-1:" : b.length + ":").getBytes(StandardCharsets.UTF_8));
                if (b != null) md.update(b);
            }
            StringBuilder sb = new StringBuilder();
            for (byte v : md.digest()) sb.append(String.format("%02x", v));
            return sb.toString();
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    /** Proof of your tap on Run for exactly one plan. Single use, expires. */
    public static final class ConfirmToken {
        final String fingerprint;
        final long mintedAt;
        private final AtomicBoolean used = new AtomicBoolean();

        private ConfirmToken(String fingerprint, long mintedAt) {
            this.fingerprint = fingerprint;
            this.mintedAt = mintedAt;
        }

        /**
         * Call only from the dialog's Run button click handler
         * ({@code SecurityActivity.confirmRoot}). Package-private so only
         * this package (the tap dialog and its tests) can mint a token.
         */
        static ConfirmToken fromTap(Plan p) {
            return new ConfirmToken(p.fingerprint, clockMs());
        }

        /** Tests: a tap that happened at {@code atMs}. */
        static ConfirmToken fromTap(Plan p, long atMs) {
            return new ConfirmToken(p.fingerprint, atMs);
        }
    }

    /** True if {@code s} has anything that makes the dialog text differ from the bytes run. */
    static boolean hasHiddenChars(String s) {
        if (s == null) return false;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c < 0x20 || c == 0x7f || c == 0x85 || c == 0xad || c == 0x61c || c == 0x180e
                    || c == 0x2028 || c == 0x2029 || (c >= 0x200b && c <= 0x200f) || (c >= 0x202a && c <= 0x202e)
                    || (c >= 0x2066 && c <= 0x2069) || c == 0xfeff) {
                return true;
            }
        }
        return false;
    }

    private final File dir;
    private final RootRunner runner;

    public RootRemedy(File dir, RootRunner runner) {
        this.dir = dir;
        this.runner = runner;
    }

    /** Plan for a ROOT fix. */
    public static Plan plan(Fix f) throws RemedyException {
        if (f.kind != Fix.Kind.ROOT || f.command == null) throw new RemedyException("not a root fix");
        String liveQuery = liveQueryOf(f.undo);
        if (hasHiddenChars(f.label) || hasHiddenChars(f.command) || hasHiddenChars(f.undo)
                || hasHiddenChars(f.backup) || hasHiddenChars(liveQuery)) {
            // what the dialog shows must be exactly what runs: no newlines, controls or bidi tricks
            throw new RemedyException("refusing a command with hidden or control characters");
        }
        return new Plan(f.label, f.command, f.undo, f.backup, liveQuery, false);
    }

    /**
     * From an undo template ending in {@link #VALUE}, the {@code su} command
     * that reads the live value at Run time. Null if this fix has a fixed undo.
     */
    static String liveQueryOf(String undo) {
        if (undo == null || !undo.contains(VALUE)) return null;
        String suffix = " " + VALUE;
        if (undo.startsWith("settings put ") && undo.endsWith(suffix)) {
            return "settings get " + undo.substring("settings put ".length(), undo.length() - suffix.length());
        }
        if (undo.startsWith("appops set ") && undo.endsWith(suffix)) {
            return "appops get " + undo.substring("appops set ".length(), undo.length() - suffix.length());
        }
        return null;
    }

    /** How many recorded root fixes can still be undone. */
    public int undoCount() {
        return loadStack().size();
    }

    /** Plan that undoes the most recent recorded fix, or null. */
    public Plan planUndoLast() {
        List<UndoEntry> stack = loadStack();
        if (stack.isEmpty()) return null;
        UndoEntry e = stack.get(stack.size() - 1);
        if (e.command.isEmpty()) return null;
        if (hasHiddenChars(e.label) || hasHiddenChars(e.command)) return null;
        return new Plan("Undo: " + e.label, e.command, null, "(undo of " + e.label + ")", true);
    }

    public File auditFile() {
        return new File(dir, "audit.log");
    }

    private void audit(String event, Plan p, String result) {
        String line = System.currentTimeMillis() / 1000 + "\t" + event + "\t" + p.id + "\t" + p.label + "\t"
                + p.commandLine() + "\t" + result.replace('\n', ' ').replace('\t', ' ') + "\n";
        if (!dir.isDirectory()) dir.mkdirs();
        try (OutputStream o = new FileOutputStream(auditFile(), true)) {
            o.write(line.getBytes(StandardCharsets.UTF_8));
        } catch (IOException ignored) {
            // the remedy itself already ran or was refused; nothing to roll back
        }
    }

    private static void write(File f, String s) throws IOException {
        File d = f.getParentFile();
        if (d != null && !d.isDirectory() && !d.mkdirs()) throw new IOException("mkdir " + d);
        try (OutputStream o = new FileOutputStream(f)) {
            o.write(s.getBytes(StandardCharsets.UTF_8));
        }
    }

    /**
     * Runs {@code p} only with a matching, unused, unexpired token on a rooted
     * device. Serialized, so a double tap can't run it twice at once. An undo
     * plan runs only while it is still the recorded undo (no replay).
     */
    public synchronized String apply(Plan p, ConfirmToken tok, boolean rooted) throws RemedyException {
        if (tok == null) {
            audit("refused", p, "no confirm token");
            throw new RemedyException("this fix needs your tap on Run first");
        }
        if (!tok.fingerprint.equals(p.fingerprint)) {
            audit("refused", p, "token for another plan");
            throw new RemedyException("that tap was for a different fix");
        }
        long age = clockMs() - tok.mintedAt;
        if (age < 0 || age > TOKEN_TTL_MS) {
            audit("refused", p, "token expired");
            throw new RemedyException("that tap expired; tap Run again");
        }
        String badTarget = badSettingsTarget(p.command);
        if (badTarget == null) badTarget = badSettingsTarget(p.liveQuery);
        if (badTarget != null) {
            audit("refused", p, badTarget);
            throw new RemedyException("refusing this fix: " + badTarget);
        }
        if (!rooted) {
            audit("refused", p, "device not rooted");
            throw new RemedyException("root fixes need a rooted device; use the settings link instead");
        }
        if (p.isUndo) {
            Plan recorded = planUndoLast();
            if (recorded == null || !recorded.command.equals(p.command)) {
                audit("refused", p, "nothing to undo (already undone or replaced)");
                throw new RemedyException("there is nothing left to undo for that fix");
            }
        }
        if (!tok.used.compareAndSet(false, true)) {
            audit("refused", p, "token already used");
            throw new RemedyException("that tap was already used");
        }
        String recordedUndo = p.undo;
        String recordedBackup = p.backup;
        String runCmd = p.command;
        if (!p.isUndo && p.liveQuery != null && !p.liveQuery.isEmpty()) {
            LiveRead live = readLive(p);
            recordedUndo = live.undo;
            recordedBackup = live.backup;
            if (p.command.contains(MINUS)) {
                try {
                    runCmd = resolveMinus(p.command, p.liveQuery, live.raw);
                } catch (IllegalArgumentException e) {
                    audit("refused", p, e.getMessage());
                    throw new RemedyException("nothing was run: " + e.getMessage());
                }
            }
        } else if (p.command.contains(MINUS)) {
            audit("refused", p, "list fix without a live read");
            throw new RemedyException("nothing was run: this fix needs the live list");
        }
        if (!p.isUndo) {
            try {
                write(new File(dir, "backups/" + p.id + ".txt"),
                        "label=" + p.label + "\ncommand=" + runCmd + "\nbackup=" + recordedBackup
                                + "\nundo=" + recordedUndo + "\nliveQuery=" + p.liveQuery + "\n");
            } catch (IOException e) {
                audit("failed", p, "backup not written: " + e);
                throw new RemedyException("no backup could be written, so nothing was run: " + e.getMessage());
            }
        }
        Result r;
        try {
            r = runner.run(runCmd);
        } catch (IOException e) {
            audit("failed", p, e.toString());
            throw new RemedyException("could not run: " + e.getMessage());
        } catch (RuntimeException e) {
            audit("failed", p, e.toString());
            throw new RemedyException("could not run: " + e);
        }
        if (r.exit != 0) {
            audit("failed", p, "exit " + r.exit + ": " + r.out);
            throw new RemedyException("the command failed (exit " + r.exit + "): " + r.out);
        }
        String note = "";
        try {
            if (p.isUndo) {
                popStack(p);
            } else if (recordedUndo != null && !recordedUndo.trim().isEmpty()) {
                pushStack(p.label, recordedUndo);
            }
        } catch (IOException e) {
            // the command DID run: say so, and point at the backup that holds the undo
            note = "\n(The change was made, but the undo record could not be saved: " + e.getMessage()
                    + (p.isUndo ? "" : "; the undo command is in backups/" + p.id + ".txt") + ")";
        }
        audit(p.isUndo ? "undone" : "applied", p, r.out + note);
        return r.out + note;
    }

    private static final class LiveRead {
        final String raw;
        final String undo;
        final String backup;
        LiveRead(String raw, String undo, String backup) {
            this.raw = raw;
            this.undo = undo;
            this.backup = backup;
        }
    }

    private LiveRead readLive(Plan p) throws RemedyException {
        Result q;
        try {
            q = runner.run(p.liveQuery);
        } catch (IOException e) {
            audit("failed", p, "live read: " + e);
            throw new RemedyException("could not read the current value, so nothing was run: " + e.getMessage());
        } catch (RuntimeException e) {
            audit("failed", p, "live read: " + e);
            throw new RemedyException("could not read the current value, so nothing was run: " + e);
        }
        if (q.exit != 0) {
            audit("failed", p, "live read exit " + q.exit + ": " + q.out);
            throw new RemedyException("could not read the current value, so nothing was run (exit "
                    + q.exit + "): " + q.out);
        }
        String raw = q.out == null ? "" : q.out.trim();
        if (raw.length() > 8192) {
            audit("failed", p, "live value too long");
            throw new RemedyException("the current value was too long to record, so nothing was run");
        }
        String undo;
        try {
            undo = formatLiveUndo(p.liveQuery, p.undo, raw);
        } catch (IllegalArgumentException e) {
            audit("failed", p, "live value refused: " + e.getMessage());
            throw new RemedyException("the current value could not be recorded, so nothing was run: " + e.getMessage());
        }
        if (hasHiddenChars(undo) || hasHiddenChars(raw)) {
            audit("failed", p, "live value has hidden characters");
            throw new RemedyException("the current value has hidden characters, so nothing was run");
        }
        String backup = p.backup == null ? ("live value was " + raw) : (p.backup + ": " + raw);
        return new LiveRead(raw, undo, backup);
    }

    /**
     * Visible for tests: the exact undo command for a live-query result.
     * {@code settings get} printing {@code null} (unset) becomes
     * {@code settings delete <namespace> <key>}, not a put of the string "null".
     * Multi-line or unsafe output is rejected so it cannot be saved as the undo.
     */
    static String formatLiveUndo(String liveQuery, String undoTemplate, String raw) {
        if (undoTemplate == null || !undoTemplate.contains(VALUE)) {
            throw new IllegalArgumentException("undo template missing " + VALUE);
        }
        String v = raw == null ? "" : raw;
        if (v.indexOf('\n') >= 0 || v.indexOf('\r') >= 0) {
            throw new IllegalArgumentException("live value is more than one line");
        }
        if (hasHiddenChars(v)) throw new IllegalArgumentException("hidden characters in the current value");
        if (liveQuery != null && liveQuery.startsWith("appops get ")) {
            String mode = parseAppopsMode(v);
            if (!isSafeAppopsMode(mode)) {
                throw new IllegalArgumentException("unrecognised appops mode: " + mode);
            }
            return replaceOnce(undoTemplate, VALUE, mode);
        }
        if (liveQuery != null && liveQuery.startsWith("settings get ")) {
            String bad = badSettingsTarget(liveQuery);
            if (bad != null) throw new IllegalArgumentException(bad);
            if (v.equals("null")) {
                return "settings delete " + liveQuery.substring("settings get ".length());
            }
            if (!isSafeSettingsValue(v)) {
                throw new IllegalArgumentException("live settings value is not a safe single value");
            }
            return replaceOnce(undoTemplate, VALUE, Detector.q(v));
        }
        throw new IllegalArgumentException("unsupported live query");
    }

    /**
     * Resolve {@code settings put secure enabled_accessibility_services {minus:SVC}}
     * against the LIVE list read at Run: remove only SVC, keep everything else as it is now.
     * Refuses if SVC is no longer on (things changed: rescan) or the live list is unsafe.
     */
    static String resolveMinus(String command, String liveQuery, String liveRaw) {
        if (!command.startsWith(ACC_PUT + MINUS) || !command.endsWith("}") || !ACC_GET.equals(liveQuery)) {
            throw new IllegalArgumentException("unsupported list fix");
        }
        String svc = command.substring((ACC_PUT + MINUS).length(), command.length() - 1);
        if (!svc.matches("[A-Za-z0-9._/]+")) throw new IllegalArgumentException("bad service name");
        String live = liveRaw == null ? "" : liveRaw.trim();
        if (live.equals("null")) live = "";
        if (!live.matches("[A-Za-z0-9._/$:]*")) throw new IllegalArgumentException("live list is not a safe value");
        java.util.List<String> keep = new java.util.ArrayList<>();
        boolean found = false;
        for (String x : live.split(":")) {
            if (x.isEmpty()) continue;
            if (x.equals(svc)) found = true;
            else keep.add(x);
        }
        if (!found) throw new IllegalArgumentException("that service is already off; things changed, rescan");
        return ACC_PUT + Detector.q(String.join(":", keep));
    }

    /**
     * PR19-3: a plain-words warning if running {@code cmd} (an undo) lowers
     * security, else null.
     */
    public static String downgradeWarning(String cmd) {
        if (cmd == null) return null;
        String c = cmd.trim();
        if (c.equals("setenforce 0")) return "This undo turns SELinux back to Permissive, which removes Android's main wall between apps and the system.";
        if (c.startsWith("settings put global adb_enabled ") && !c.endsWith(" 0") && !c.endsWith(" '0'")) {
            return "This undo turns USB debugging back on.";
        }
        if (c.startsWith(ACC_PUT)) return "This undo re-enables an accessibility service that was flagged, so it can read your screen and tap for you again.";
        if (c.startsWith("appops set ") && !c.endsWith(" ignore") && !c.endsWith(" deny")) {
            return "This undo gives an app back a risky permission (drawing over apps or installing apps).";
        }
        if (c.startsWith("pm enable ")) return "This undo turns a flagged app back on.";
        return null;
    }

    /** Message shown when root actions need a screen lock (PR19-7). */
    public static final String NEED_LOCK_SCREEN = "Root fixes need a secure screen lock (PIN, pattern or password) so only you can confirm them. "
            + "Set one in Settings > Security > Screen lock, then try again. Scanning still works without one.";

    /** PR19-7: null if root actions may proceed to the credential prompt, else the refusal message. */
    public static String lockScreenRefusal(boolean deviceSecure) {
        return deviceSecure ? null : NEED_LOCK_SCREEN;
    }

    /** Visible for tests: turn a live-query result into the token inserted at {@link #VALUE}. */
    static String formatLive(String liveQuery, String raw) {
        String v = raw == null ? "" : raw;
        if (v.indexOf('\n') >= 0 || v.indexOf('\r') >= 0) {
            throw new IllegalArgumentException("live value is more than one line");
        }
        if (liveQuery != null && liveQuery.startsWith("appops get ")) {
            String mode = parseAppopsMode(v);
            if (!isSafeAppopsMode(mode)) {
                throw new IllegalArgumentException("unrecognised appops mode: " + mode);
            }
            return mode;
        }
        if (liveQuery != null && liveQuery.startsWith("settings get ") && v.equals("null")) {
            throw new IllegalArgumentException("unset settings keys use settings delete, not a quoted null");
        }
        if (hasHiddenChars(v) || !isSafeSettingsValue(v)) {
            throw new IllegalArgumentException("live settings value is not a safe single value");
        }
        return Detector.q(v);
    }

    /**
     * Null if {@code cmd} is not a settings command or names a valid target;
     * otherwise why it is refused. Namespace must be system, secure or global
     * and the key must match [a-z0-9_]+.
     */
    static String badSettingsTarget(String cmd) {
        if (cmd == null || !cmd.startsWith("settings ")) return null;
        String[] w = cmd.split(" ", 5);
        if (w.length < 4 || !(w[1].equals("get") || w[1].equals("put") || w[1].equals("delete"))) {
            return "malformed settings command";
        }
        if (!(w[2].equals("system") || w[2].equals("secure") || w[2].equals("global"))) {
            return "settings namespace not allowed: " + w[2];
        }
        if (!w[3].matches("[a-z0-9_]+")) return "settings key not allowed: " + w[3];
        return null;
    }

    /** Letters, digits, and the punctuation in component / settings lists (incl. commas); no spaces, quotes or shell metacharacters. */
    static boolean isSafeSettingsValue(String v) {
        if (v == null) return false;
        for (int i = 0; i < v.length(); i++) {
            char c = v.charAt(i);
            boolean ok = (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')
                    || c == '.' || c == '_' || c == '/' || c == ':' || c == '$' || c == '+' || c == '-' || c == ',';
            if (!ok) return false;
        }
        return true;
    }

    /** Parse {@code appops get} output; missing / "No operations" → {@code default}. */
    static String parseAppopsMode(String raw) {
        if (raw == null) return "default";
        String text = raw.replace("\r", "").trim();
        if (text.isEmpty() || text.toLowerCase().contains("no operations")) return "default";
        String mode = null;
        for (String line : text.split("\n")) {
            int semi = line.indexOf(';');
            String cut = semi >= 0 ? line.substring(0, semi) : line;
            int c = cut.lastIndexOf(':');
            if (c < 0) continue;
            String rest = cut.substring(c + 1).trim();
            if (rest.isEmpty()) continue;
            int sp = indexOfModeEnd(rest);
            if (sp > 0) rest = rest.substring(0, sp);
            if (!rest.isEmpty()) mode = rest;
        }
        if (mode == null) {
            String t = text.trim();
            if (t.indexOf(' ') < 0 && t.indexOf(':') < 0 && t.indexOf(';') < 0) mode = t;
        }
        return mode == null ? "default" : mode;
    }

    private static int indexOfModeEnd(String rest) {
        for (int i = 0; i < rest.length(); i++) {
            char c = rest.charAt(i);
            if (!(c >= 'A' && c <= 'Z') && !(c >= 'a' && c <= 'z') && !(c >= '0' && c <= '9') && c != '_') {
                return i;
            }
        }
        return -1;
    }

    static boolean isSafeAppopsMode(String mode) {
        if (mode == null || mode.isEmpty() || mode.length() > 32) return false;
        for (int i = 0; i < mode.length(); i++) {
            char c = mode.charAt(i);
            if (!(c >= 'A' && c <= 'Z') && !(c >= 'a' && c <= 'z') && !(c >= '0' && c <= '9') && c != '_') {
                return false;
            }
        }
        return true;
    }

    static String replaceOnce(String template, String needle, String replacement) {
        int i = template.indexOf(needle);
        if (i < 0) return template;
        return template.substring(0, i) + replacement + template.substring(i + needle.length());
    }

    private static final class UndoEntry {
        final String label;
        final String command;
        UndoEntry(String label, String command) {
            this.label = label;
            this.command = command;
        }
    }

    private File historyFile() { return new File(dir, "undo-history.txt"); }
    private File lastFile() { return new File(dir, "undo-last.txt"); }

    private List<UndoEntry> loadStack() {
        List<UndoEntry> out = new ArrayList<>();
        File hist = historyFile();
        File last = lastFile();
        try {
            if (hist.isFile()) {
                String text = new String(Files.readAllBytes(hist.toPath()), StandardCharsets.UTF_8);
                String[] lines = text.split("\n", -1);
                // trailing empty line from a final newline is ignored
                int n = lines.length;
                if (n > 0 && lines[n - 1].isEmpty()) n--;
                for (int i = 0; i + 1 < n; i += 2) {
                    String label = lines[i];
                    String command = lines[i + 1];
                    if (command == null || command.trim().isEmpty()) continue;
                    if (hasHiddenChars(label) || hasHiddenChars(command)) continue;
                    out.add(new UndoEntry(label, command));
                }
            } else if (last.isFile()) {
                String[] l = new String(Files.readAllBytes(last.toPath()), StandardCharsets.UTF_8).split("\n", 2);
                if (l.length >= 2 && !l[1].trim().isEmpty()
                        && !hasHiddenChars(l[0]) && !hasHiddenChars(l[1].trim())) {
                    out.add(new UndoEntry(l[0], l[1].trim()));
                }
            }
        } catch (IOException e) {
            return new ArrayList<>();
        }
        return out;
    }

    private void saveStack(List<UndoEntry> stack) throws IOException {
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("mkdir " + dir);
        StringBuilder sb = new StringBuilder();
        for (UndoEntry e : stack) {
            sb.append(e.label).append('\n').append(e.command).append('\n');
        }
        File hist = historyFile();
        File tmp = new File(hist.getPath() + ".tmp");
        write(tmp, sb.toString());
        if (!tmp.renameTo(hist)) {
            write(hist, sb.toString());
            tmp.delete();
        }
        File last = lastFile();
        if (stack.isEmpty()) {
            File done = new File(dir, "undo-done-cleared.txt");
            if (last.isFile() && !last.renameTo(done)) last.delete();
            // leave an empty history file so we don't re-import a stale undo-last
        } else {
            UndoEntry top = stack.get(stack.size() - 1);
            write(last, top.label + "\n" + top.command);
        }
    }

    private void pushStack(String label, String command) throws IOException {
        List<UndoEntry> stack = loadStack();
        stack.add(new UndoEntry(label, command));
        while (stack.size() > UNDO_HISTORY) stack.remove(0);
        saveStack(stack);
    }

    private void popStack(Plan p) throws IOException {
        List<UndoEntry> stack = loadStack();
        if (stack.isEmpty() || !stack.get(stack.size() - 1).command.equals(p.command)) {
            throw new IOException("undo stack no longer has that fix");
        }
        UndoEntry e = stack.remove(stack.size() - 1);
        saveStack(stack);
        write(new File(dir, "undo-done-" + p.id + ".txt"), e.label + "\n" + e.command);
    }

    /**
     * The real runner: {@code su -c <command>} (argv is exactly {"su","-c",command}).
     * Stdout is the result; stderr is drained and discarded so a su/Magisk
     * warning cannot become a live undo value. The time limit also covers a
     * su that prints nothing and waits (e.g. a root grant prompt nobody
     * answers): streams are drained on their own threads, so {@code waitFor}
     * is what decides. No network.
     */
    public static final class SuRunner implements RootRunner {
        private final long timeoutSec;

        public SuRunner() {
            this(30);
        }

        SuRunner(long timeoutSec) {
            this.timeoutSec = timeoutSec;
        }

        @Override
        public Result run(String command) throws IOException {
            Process pr = new ProcessBuilder("su", "-c", command).start();
            try {
                pr.getOutputStream().close(); // su must not wait for input
            } catch (IOException ignored) {
                // already closed
            }
            final StringBuffer sb = new StringBuffer();
            final Process proc = pr;
            Thread reader = new Thread(() -> {
                try (BufferedReader r = new BufferedReader(new InputStreamReader(proc.getInputStream(), StandardCharsets.UTF_8))) {
                    String l;
                    while ((l = r.readLine()) != null) {
                        if (sb.length() < 16384) sb.append(l).append('\n'); // keep draining past the cap
                    }
                } catch (IOException ignored) {
                    // process died
                }
            }, "qsec-su-out");
            reader.setDaemon(true);
            reader.start();
            Thread err = new Thread(() -> {
                try (BufferedReader r = new BufferedReader(new InputStreamReader(proc.getErrorStream(), StandardCharsets.UTF_8))) {
                    while (r.readLine() != null) {
                        // drain stderr so a warning cannot fill the pipe or enter the result
                    }
                } catch (IOException ignored) {
                    // process died
                }
            }, "qsec-su-err");
            err.setDaemon(true);
            err.start();
            try {
                if (!pr.waitFor(timeoutSec, TimeUnit.SECONDS)) {
                    pr.destroyForcibly();
                    return new Result(124, "timed out after " + timeoutSec + " s");
                }
                reader.join(2000);
                err.join(1000);
            } catch (InterruptedException e) {
                pr.destroyForcibly();
                Thread.currentThread().interrupt();
                return new Result(130, "interrupted");
            }
            return new Result(pr.exitValue(), sb.toString().trim());
        }
    }
}
