package com.kokannadian.lillith.qsec;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.concurrent.TimeUnit;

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
        public final long fingerprint;
        final boolean isUndo;

        Plan(String label, String command, String undo, String backup, boolean isUndo) {
            this.label = label;
            this.command = command;
            this.undo = undo;
            this.backup = backup;
            this.isUndo = isUndo;
            long h = 1125899906842597L;
            for (char c : (label + "\u0000" + command + "\u0000" + undo).toCharArray()) h = 31 * h + c;
            this.fingerprint = h;
            this.id = "rr-" + Long.toHexString(h & 0xffffffffffffL);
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

    /** Proof of your tap on Run for exactly one plan. Single use. */
    public static final class ConfirmToken {
        final long fingerprint;
        boolean used;

        private ConfirmToken(long fingerprint) {
            this.fingerprint = fingerprint;
        }

        /** Call only from the dialog's Run button click handler. */
        public static ConfirmToken fromTap(Plan p) {
            return new ConfirmToken(p.fingerprint);
        }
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
        return new Plan(f.label, f.command, f.undo, f.backup, false);
    }

    /** Plan that undoes the last applied fix, or null. */
    public Plan planUndoLast() {
        File last = new File(dir, "undo-last.txt");
        if (!last.isFile()) return null;
        try {
            String[] l = new String(Files.readAllBytes(last.toPath()), StandardCharsets.UTF_8).split("\n", 2);
            if (l.length < 2 || l[1].trim().isEmpty()) return null;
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

    /** Runs {@code p} only with a matching, unused token on a rooted device. */
    public String apply(Plan p, ConfirmToken tok, boolean rooted) throws RemedyException {
        if (tok == null) {
            audit("refused", p, "no confirm token");
            throw new RemedyException("this fix needs your tap on Run first");
        }
        if (tok.used || tok.fingerprint != p.fingerprint) {
            audit("refused", p, "token for another plan or already used");
            throw new RemedyException("that tap was for a different fix");
        }
        if (!rooted) {
            audit("refused", p, "device not rooted");
            throw new RemedyException("root fixes need a rooted device; use the settings link instead");
        }
        tok.used = true;
        try {
            if (!p.isUndo) {
                write(new File(dir, "backups/" + p.id + ".txt"),
                        "label=" + p.label + "\ncommand=" + p.command + "\nbackup=" + p.backup + "\nundo=" + p.undo + "\n");
            }
            Result r = runner.run(p.command);
            if (r.exit != 0) {
                audit("failed", p, "exit " + r.exit + ": " + r.out);
                throw new RemedyException("the command failed (exit " + r.exit + "): " + r.out);
            }
            File last = new File(dir, "undo-last.txt");
            if (p.isUndo) {
                if (!last.renameTo(new File(dir, "undo-done-" + p.id + ".txt"))) last.delete();
                audit("undone", p, r.out);
            } else {
                write(last, p.label + "\n" + (p.undo == null ? "" : p.undo));
                audit("applied", p, r.out);
            }
            return r.out;
        } catch (IOException e) {
            audit("failed", p, e.toString());
            throw new RemedyException("could not run: " + e.getMessage());
        }
    }

    /** The real runner: {@code su -c <command>} with a 30 s limit, no network. */
    public static final class SuRunner implements RootRunner {
        @Override
        public Result run(String command) throws IOException {
            Process pr = new ProcessBuilder("su", "-c", command).redirectErrorStream(true).start();
            StringBuilder sb = new StringBuilder();
            try (BufferedReader r = new BufferedReader(new InputStreamReader(pr.getInputStream(), StandardCharsets.UTF_8))) {
                String l;
                while ((l = r.readLine()) != null && sb.length() < 16384) sb.append(l).append('\n');
            }
            try {
                if (!pr.waitFor(30, TimeUnit.SECONDS)) {
                    pr.destroy();
                    return new Result(124, "timed out");
                }
            } catch (InterruptedException e) {
                pr.destroy();
                Thread.currentThread().interrupt();
                return new Result(130, "interrupted");
            }
            return new Result(pr.exitValue(), sb.toString().trim());
        }
    }
}
