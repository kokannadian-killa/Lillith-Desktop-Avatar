package com.kokannadian.lillith.swarm;

import java.util.ArrayList;
import java.util.List;

/**
 * Hides device-action proposal blocks from what the user sees, hears and what is saved in chat
 * history. Removes every block that starts with a line "=== PROPOSE ..." up to its
 * "=== END PROPOSE" line; an unclosed or malformed block is removed to the end of the text.
 * Stray "=== END PROPOSE" lines and a half-streamed marker at the very end are removed too.
 * Display only: the proposal check always reads the original text.
 *
 * Pure Java (no android.*), for the JVM tests.
 */
public final class ProposalDisplay {
    /** Shown when a reply was nothing but proposal blocks. */
    public static final String ONLY_PROPOSAL = "I need your yes for this one, babe.";

    private ProposalDisplay() {}

    /** True if the text has anything that looks like a proposal marker. */
    public static boolean hasBlock(String text) {
        if (text == null) return false;
        for (String l : text.split("\n")) {
            String t = l.trim();
            if (t.startsWith("=== PROPOSE") || t.equals("=== END PROPOSE")) return true;
        }
        return false;
    }

    /**
     * The text without proposal blocks. When {@code finished} and nothing else is left but there
     * was a block, returns {@link #ONLY_PROPOSAL}. While streaming ({@code finished} false) an
     * empty result stays empty.
     */
    public static String visible(String text, boolean finished) {
        if (text == null || text.isEmpty()) return text == null ? "" : text;
        String[] lines = text.replace("\r\n", "\n").split("\n", -1);
        List<String> out = new ArrayList<>();
        boolean in = false;
        boolean removed = false;
        for (int i = 0; i < lines.length; i++) {
            String t = lines[i].trim();
            if (in) {
                removed = true;
                if (t.equals("=== END PROPOSE")) in = false;
                continue;
            }
            if (t.startsWith("=== PROPOSE")) { in = true; removed = true; continue; }
            if (t.equals("=== END PROPOSE")) { removed = true; continue; }
            // A marker still being streamed in at the end of the text so far.
            if (i == lines.length - 1 && t.length() >= 4 && t.startsWith("=")
                    && ("=== PROPOSE".startsWith(t) || (t.length() > "=== END".length() && "=== END PROPOSE".startsWith(t)))) {
                removed = true;
                continue;
            }
            out.add(lines[i]);
        }
        StringBuilder sb = new StringBuilder();
        for (String l : out) {
            if (sb.length() > 0) sb.append('\n');
            sb.append(l);
        }
        String s = sb.toString().replaceAll("\n{3,}", "\n\n").trim();
        if (s.isEmpty() && removed && finished) return ONLY_PROPOSAL;
        return removed ? s : text;
    }
}
