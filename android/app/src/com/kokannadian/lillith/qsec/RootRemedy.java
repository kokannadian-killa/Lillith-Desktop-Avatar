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
 * applied remedy can be undone (again with a tap on its own dialog).
 * Nothing is uninstalled or deleted here.
 */
public final class RootRemedy {
    /** Runs one command as root. */
    public interface RootRunner {
        /** Exit code and output of {@code su -c <command>}. */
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
        /** SHA-256 over every field of the plan (hex). */
        public final String fingerprint;
        final boolean isUndo;

        Plan(String label, String command, String undo, String backup, boolean isUndo) {
            this.label = label;
            this.command = command;
            this.undo = undo;
            this.backup = backup;
            this.isUndo = isUndo;
            this.fingerprint = fingerprintOf(label, command, undo, backup, isUndo);
            this.id = "rr-" + fingerprint.substring(0, 12);
        }

        /** The exact command line run (shown on the dialog). */
        public String commandLine() {
            return "su -c " + Detector.q(command);
        }

        /** Dialog text: exact command, backup, undo. */
        public String dialogText() {
            return "REAL ROOT COMMAND — review carefully\n\n$ " + commandLine()
                    + "\n\nBackup kept first: " + (backup == null ? "(none)" : backup)
                    + "\nUndo: " + (undo == null ? "not possible for this action" : "su -c " + Detector.q(undo));
        }
    }

    /** How long a tap on Run stays valid. */
    static final long TOKEN_TTL_MS = 120_000;

    static long clockMs() {
        return System.currentTimeMillis();
    }

    /** SHA-256 of every field, length-prefixed so fields can't run into each other. */
    static String fingerprintOf(String label, String command, String undo, String backup, boolean isUndo) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            String[] parts = {isUndo ? "undo" : "apply", label, command, undo, backup};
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

        /** Call only from the dialog's Run button click handler. */
        public static ConfirmToken fromTap(Plan p) {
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
            if (c < 0x20 || c == 0x7f || (c >= 0x200b && c <= 0x200f) || (c >= 0x202a && c <= 0x202e)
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
        if (hasHiddenChars(f.label) || hasHiddenChars(f.command) || hasHiddenChars(f.undo) || hasHiddenChars(f.backup)) {
            // what the dialog shows must be exactly what runs: no newlines, controls or bidi tricks
            throw new RemedyException("refusing a command with hidden or control characters");
        }
        return new Plan(f.label, f.command, f.undo, f.backup, false);
    }

    /** Plan that undoes the last applied fix, or null. */
    public Plan planUndoLast() {
        File last = new File(dir, "undo-last.txt");
        if (!last.isFile()) return null;
        try {
            String[] l = new String(Files.readAllBytes(last.toPath()), StandardCharsets.UTF_8).split("\n", 2);
            if (l.length < 2 || l[1].trim().isEmpty()) return null;
            if (hasHiddenChars(l[0]) || hasHiddenChars(l[1].trim())) return null;
            return new Plan("Undo: " + l[0], l[1].trim(), null, "(undo of " + l[0] + ")", true);
        } catch (IOException e) {
            return null;
        }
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
        if (!p.isUndo) {
            try {
                write(new File(dir, "backups/" + p.id + ".txt"),
                        "label=" + p.label + "\ncommand=" + p.command + "\nbackup=" + p.backup + "\nundo=" + p.undo + "\n");
            } catch (IOException e) {
                audit("failed", p, "backup not written: " + e);
                throw new RemedyException("no backup could be written, so nothing was run: " + e.getMessage());
            }
        }
        Result r;
        try {
            r = runner.run(p.command);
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
        File last = new File(dir, "undo-last.txt");
        try {
            if (p.isUndo) {
                if (!last.renameTo(new File(dir, "undo-done-" + p.id + ".txt")) && !last.delete()) {
                    throw new IOException("can't clear " + last);
                }
            } else {
                write(last, p.label + "\n" + (p.undo == null ? "" : p.undo));
            }
        } catch (IOException e) {
            // the command DID run: say so, and point at the backup that holds the undo
            note = "\n(The change was made, but the undo record could not be saved: " + e.getMessage()
                    + (p.isUndo ? "" : "; the undo command is in backups/" + p.id + ".txt") + ")";
        }
        audit(p.isUndo ? "undone" : "applied", p, r.out + note);
        return r.out + note;
    }

    /**
     * The real runner: {@code su -c <command>} (argv is exactly {"su","-c",command}).
     * The time limit also covers a su that prints nothing and waits (e.g. a root
     * grant prompt nobody answers): output is drained on its own thread, so
     * {@code waitFor} is what decides. No network.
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
            Process pr = new ProcessBuilder("su", "-c", command).redirectErrorStream(true).start();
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
            try {
                if (!pr.waitFor(timeoutSec, TimeUnit.SECONDS)) {
                    pr.destroyForcibly();
                    return new Result(124, "timed out after " + timeoutSec + " s");
                }
                reader.join(2000);
            } catch (InterruptedException e) {
                pr.destroyForcibly();
                Thread.currentThread().interrupt();
                return new Result(130, "interrupted");
            }
            return new Result(pr.exitValue(), sb.toString().trim());
        }
    }
}
