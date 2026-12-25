package com.kokannadian.lillith.swarm;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Reads device-action proposals out of Lillith's or a swarm bot's reply (untrusted model text).
 * Only a strict block is accepted:
 * <pre>
 * === PROPOSE open
 * package: org.example.app
 * === END PROPOSE
 * </pre>
 * Types are an allowlist (list, read, create, overwrite, delete, apps, open, termux); each type
 * takes only its own keys, once each. Anything malformed is ignored, never guessed. Parsing only
 * describes an action: it never runs or approves anything. Who may hand text in is decided by
 * {@link DeviceAccess#offerModelReply}.
 *
 * Pure Java (no android.*), for the JVM tests.
 */
final class ActionProposals {
    static final int MAX_REPLY_CHARS = 64 * 1024;
    static final int MAX_BLOCKS = 3;
    static final int MAX_BLOCK_CHARS = 16 * 1024;
    static final int MAX_LINE = 2200;
    static final Set<String> TYPES = new HashSet<>(Arrays.asList(
            "list", "read", "create", "overwrite", "delete", "apps", "open", "termux"));

    private ActionProposals() {}

    /** One parsed proposal, not yet checked against the switches, folders or paths. */
    static final class P {
        String type;
        String folder; // picked folder: 1-based number or exact tree URI; null = the only picked folder
        String path;
        String pkg;
        String command;
        String workdir;
        String content; // create / overwrite
    }

    static final class Result {
        final List<P> proposals = new ArrayList<>();
        final List<String> notes = new ArrayList<>();
    }

    static Result parse(String reply) {
        Result r = new Result();
        if (reply == null || reply.isEmpty()) return r;
        if (reply.length() > MAX_REPLY_CHARS) {
            r.notes.add("Reply too long to look for proposals; none taken.");
            return r;
        }
        String[] lines = reply.replace("\r\n", "\n").split("\n", -1);
        int i = 0;
        int blocks = 0;
        while (i < lines.length) {
            String t = lines[i].trim();
            if (!t.startsWith("=== PROPOSE")) { i++; continue; }
            int start = i;
            String type = t.equals("=== PROPOSE") ? "" : (t.startsWith("=== PROPOSE ") ? t.substring(12).trim() : null);
            // collect until END
            List<String> body = new ArrayList<>();
            boolean closed = false;
            i++;
            while (i < lines.length) {
                if (lines[i].trim().equals("=== END PROPOSE")) { closed = true; break; }
                if (lines[i].trim().startsWith("=== PROPOSE")) break; // nested start: malformed
                body.add(lines[i]);
                i++;
            }
            if (closed) i++;
            blocks++;
            if (blocks > MAX_BLOCKS) {
                r.notes.add("Ignored a proposal over the limit of " + MAX_BLOCKS + " per reply.");
                continue;
            }
            if (!closed) { r.notes.add("Ignored a proposal without === END PROPOSE."); continue; }
            if (type == null || !TYPES.contains(type)) { r.notes.add("Ignored a proposal of an unknown type."); continue; }
            int size = 0;
            for (String b : body) size += b.length() + 1;
            if (size > MAX_BLOCK_CHARS) { r.notes.add("Ignored a proposal that is too long."); continue; }
            P p = parseBody(type, body, r);
            if (p != null) r.proposals.add(p);
            if (start < 0) break;
        }
        return r;
    }

    private static P parseBody(String type, List<String> body, Result r) {
        P p = new P();
        p.type = type;
        Set<String> seen = new HashSet<>();
        boolean inContent = false;
        boolean contentStarted = false;
        StringBuilder content = new StringBuilder();
        for (String raw : body) {
            if (inContent) {
                // Kept exactly as written, including leading blank lines.
                if (contentStarted) content.append('\n');
                content.append(raw);
                contentStarted = true;
                continue;
            }
            String l = raw.trim();
            if (l.isEmpty()) continue;
            if (l.equals("=== CONTENT")) {
                if (!type.equals("create") && !type.equals("overwrite")) { r.notes.add("Ignored a proposal with content for a type that has none."); return null; }
                if (!seen.add("content")) { r.notes.add("Ignored a proposal with content twice."); return null; }
                inContent = true;
                continue;
            }
            if (raw.length() > MAX_LINE) { r.notes.add("Ignored a proposal with a line that is too long."); return null; }
            int c = l.indexOf(':');
            if (c <= 0) { r.notes.add("Ignored a proposal with a line that is not \"key: value\"."); return null; }
            String k = l.substring(0, c).trim().toLowerCase(java.util.Locale.ROOT);
            String v = l.substring(c + 1).trim();
            if (!allowedKey(type, k)) { r.notes.add("Ignored a proposal with an unknown field (" + safe(k) + ")."); return null; }
            if (!seen.add(k)) { r.notes.add("Ignored a proposal with a field twice."); return null; }
            if (hasControl(v)) { r.notes.add("Ignored a proposal with control characters."); return null; }
            switch (k) {
                case "folder": p.folder = v; break;
                case "path": p.path = v; break;
                case "package": p.pkg = v; break;
                case "command": p.command = v; break;
                default: p.workdir = v; break;
            }
        }
        if (inContent) p.content = content.toString();
        // required fields
        boolean ok;
        switch (type) {
            case "list": ok = true; break;
            case "read": case "delete": ok = p.path != null && !p.path.isEmpty(); break;
            case "create": case "overwrite": ok = p.path != null && !p.path.isEmpty(); break;
            case "apps": ok = true; break;
            case "open": ok = p.pkg != null && !p.pkg.isEmpty(); break;
            default: ok = p.command != null && !p.command.isEmpty(); break;
        }
        if (!ok) { r.notes.add("Ignored a proposal missing a required field."); return null; }
        return p;
    }

    private static boolean allowedKey(String type, String k) {
        switch (type) {
            case "list": return k.equals("folder") || k.equals("path");
            case "read": case "create": case "overwrite": case "delete": return k.equals("folder") || k.equals("path");
            case "open": return k.equals("package");
            case "termux": return k.equals("command") || k.equals("workdir");
            default: return false;
        }
    }

    static boolean hasControl(String s) {
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            if (ch < 0x20 || ch == 0x7f || (ch >= 0x80 && ch <= 0x9f) || ch == '\u2028' || ch == '\u2029'
                    || (ch >= '\u202a' && ch <= '\u202e') || (ch >= '\u2066' && ch <= '\u2069')) return true;
        }
        return false;
    }

    private static String safe(String k) {
        String s = k.replaceAll("[^a-z0-9_\\-]", "?");
        return s.length() > 30 ? s.substring(0, 30) : s;
    }

    /** Instruction text for the model, so it knows the block format. Only shown while device access is on. */
    static String instructions() {
        return "Device actions: you cannot do anything on this phone yourself. You may ASK by adding a block "
                + "exactly like this, which the user sees as an approval card and must approve:\n"
                + "=== PROPOSE open\n"
                + "package: org.example.app\n"
                + "=== END PROPOSE\n"
                + "Types: open (package), apps, list (folder, path), read (folder, path), create or overwrite "
                + "(folder, path, then a line === CONTENT and the content), delete (folder, path), termux "
                + "(command, workdir). Never say an action is approved or done; only the user's tap decides.";
    }
}
