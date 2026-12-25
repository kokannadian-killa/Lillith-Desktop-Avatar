package com.kokannadian.lillith.swarm;

/**
 * Termux command output, for display only. Termux sends back exit code, stdout and stderr through
 * a PendingIntent; this formats them into plain text. The text is never parsed for proposals,
 * never approves anything and is never sent to the model. Long output is cut safely (never in the
 * middle of a surrogate pair) and control / bidi characters are shown as '?' so output cannot
 * redraw or disguise what is on screen.
 *
 * Pure Java (no android.*), for the JVM tests.
 */
public final class TermuxOutput {
    public static final int MAX_STREAM_CHARS = 8 * 1024;
    public static final int MAX_COMMAND_CHARS = 200;

    private TermuxOutput() {}

    /** One finished (or failed) Termux command. */
    public static final class Entry {
        public final String command;
        public final boolean finished;
        public final Integer exitCode;
        public final String stdout, stderr, error;
        public final long stdoutOriginal, stderrOriginal;

        public Entry(String command, boolean finished, Integer exitCode, String stdout, String stderr, String error,
                     long stdoutOriginal, long stderrOriginal) {
            this.command = command;
            this.finished = finished;
            this.exitCode = exitCode;
            this.stdout = stdout;
            this.stderr = stderr;
            this.error = error;
            this.stdoutOriginal = stdoutOriginal;
            this.stderrOriginal = stderrOriginal;
        }
    }

    public static Entry waiting(String command) {
        return new Entry(command, false, null, null, null, null, -1, -1);
    }

    /** Display text for one entry. */
    public static String format(Entry e) {
        StringBuilder sb = new StringBuilder();
        sb.append("$ ").append(clean(cut(e.command == null ? "" : e.command, MAX_COMMAND_CHARS)[0])).append('\n');
        if (!e.finished) {
            sb.append("(waiting for Termux to send the output)");
            return sb.toString();
        }
        if (e.error != null && !e.error.isEmpty()) sb.append("Termux error: ").append(clean(cut(e.error, 1000)[0])).append('\n');
        sb.append("Exit code: ").append(e.exitCode == null ? "(none)" : e.exitCode.toString()).append('\n');
        stream(sb, "Output", e.stdout, e.stdoutOriginal);
        stream(sb, "Errors", e.stderr, e.stderrOriginal);
        return sb.toString().trim();
    }

    private static void stream(StringBuilder sb, String name, String s, long original) {
        if (s == null || s.isEmpty()) {
            sb.append(name).append(": (empty)\n");
            return;
        }
        String[] c = cut(s, MAX_STREAM_CHARS);
        sb.append(name).append(":\n").append(clean(c[0]));
        if (!c[0].endsWith("\n")) sb.append('\n');
        if (c[1].equals("1") || original > s.length()) {
            sb.append("...[cut: showing ").append(c[0].length()).append(" of ")
              .append(original > s.length() ? original : s.length()).append(" characters]\n");
        }
    }

    /** Returns {text, "1" if cut}. Never splits a surrogate pair. */
    static String[] cut(String s, int max) {
        if (s.length() <= max) return new String[] {s, "0"};
        int end = max;
        if (end > 0 && Character.isHighSurrogate(s.charAt(end - 1))) end--;
        return new String[] {s.substring(0, end), "1"};
    }

    /** Control characters (except newline and tab) and bidi overrides become '?'. */
    static String clean(String s) {
        StringBuilder sb = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            boolean bad = (ch < 0x20 && ch != '\n' && ch != '\t') || ch == 0x7f || (ch >= 0x80 && ch <= 0x9f)
                    || ch == '\u2028' || ch == '\u2029' || (ch >= '\u202a' && ch <= '\u202e') || (ch >= '\u2066' && ch <= '\u2069');
            sb.append(bad ? '?' : ch);
        }
        return sb.toString();
    }
}
