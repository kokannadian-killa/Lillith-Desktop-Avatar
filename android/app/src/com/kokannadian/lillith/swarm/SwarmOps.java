package com.kokannadian.lillith.swarm;

import java.util.ArrayList;
import java.util.List;

/**
 * Reads a bot's reply (untrusted model output) for file requests. The bot is asked to use blocks:
 * <pre>
 * === WRITE path/relative.txt
 * ...content...
 * === END
 * === DELETE path/old.txt
 * </pre>
 * Anything else is the bot's text result. At most {@link #MAX_OPS} requests per task; content is
 * capped at {@link SwarmPaths#MAX_FILE_BYTES}. Paths are not trusted here: {@link SwarmPaths} checks them.
 */
final class SwarmOps {
    static final int MAX_OPS = 3;

    private SwarmOps() {}

    static final class Op {
        final boolean delete;
        final String path;
        final String content;
        Op(boolean delete, String path, String content) {
            this.delete = delete;
            this.path = path;
            this.content = content;
        }
    }

    static final class Parsed {
        final String text;
        final List<Op> ops;
        final List<String> notes;
        Parsed(String text, List<Op> ops, List<String> notes) {
            this.text = text;
            this.ops = ops;
            this.notes = notes;
        }
    }

    static String workPrompt(String goal, String bot, String task) {
        return "You are " + bot + ", one of Lillith's helper bots. Do this one task by writing text.\n"
                + "Overall goal: " + goal + "\n"
                + "Your task: " + task + "\n\n"
                + "Write your result as plain text. To save a file, add a block exactly like this:\n"
                + "=== WRITE filename.txt\n"
                + "(file content)\n"
                + "=== END\n"
                + "Use a short relative file name. Do not use commands. Keep it short.";
    }

    static Parsed parse(String reply) {
        StringBuilder text = new StringBuilder();
        List<Op> ops = new ArrayList<>();
        List<String> notes = new ArrayList<>();
        if (reply == null) return new Parsed("", ops, notes);
        String[] lines = reply.replace("\r\n", "\n").split("\n", -1);
        int i = 0;
        while (i < lines.length) {
            String l = lines[i];
            String t = l.trim();
            if (t.startsWith("=== WRITE ") || t.startsWith("=== WRITE\t")) {
                String path = t.substring("=== WRITE".length()).trim();
                StringBuilder content = new StringBuilder();
                boolean closed = false;
                i++;
                while (i < lines.length) {
                    if (lines[i].trim().equals("=== END")) {
                        closed = true;
                        break;
                    }
                    if (content.length() > 0) content.append('\n');
                    content.append(lines[i]);
                    i++;
                }
                i++; // past === END (or end of reply)
                if (!closed) {
                    notes.add("Ignored a WRITE block without === END (" + shortPath(path) + ")");
                    continue;
                }
                if (ops.size() >= MAX_OPS) {
                    notes.add("Ignored a file request over the limit of " + MAX_OPS + " per task");
                    continue;
                }
                String c = content.toString();
                if (path.equals("filename.txt") && (c.trim().isEmpty() || c.trim().equals("(file content)"))) {
                    notes.add("Ignored the example file copied from the instructions");
                    continue;
                }
                if (!c.isEmpty()) c = c + "\n";
                if (c.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > SwarmPaths.MAX_FILE_BYTES) {
                    notes.add("Ignored a file bigger than " + (SwarmPaths.MAX_FILE_BYTES / 1024) + " KB (" + shortPath(path) + ")");
                    continue;
                }
                ops.add(new Op(false, path, c));
            } else if (t.startsWith("=== DELETE ") || t.equals("=== DELETE")) {
                String path = t.length() > "=== DELETE".length() ? t.substring("=== DELETE".length()).trim() : "";
                if (ops.size() >= MAX_OPS) notes.add("Ignored a file request over the limit of " + MAX_OPS + " per task");
                else ops.add(new Op(true, path, null));
                i++;
            } else {
                if (text.length() > 0) text.append('\n');
                text.append(l);
                i++;
            }
        }
        String res = text.toString().trim();
        if (res.length() > 4000) res = res.substring(0, 4000) + "\n[...]";
        return new Parsed(res, ops, notes);
    }

    private static String shortPath(String p) {
        if (p == null) return "";
        p = p.replaceAll("[\\p{Cntrl}]", "?");
        return p.length() > 60 ? p.substring(0, 60) + "..." : p;
    }
}
