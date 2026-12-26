package com.kokannadian.lillith;

import java.util.List;

/**
 * Keeps one Android chat request inside a 2,048-token context (the phone's
 * default when RAM is tight, {@link LlmConfig#contextFor}).
 *
 * <p>The prompt may use at most {@link #PROMPT_TOKENS} tokens, which leaves
 * at least 500 for her reply. Tokens are counted with a conservative
 * estimate (about 3 characters per token on her persona and chat), so the
 * real count stays under the limit. Oldest history goes first, then the
 * recalled memory notes, then the middle of an over-long newest message.
 * The system turn (persona, hard limit, safeword rules) is never cut.
 */
final class PromptBudget {
    private PromptBudget() {}

    /** Context size chat is built to fit. */
    static final int CONTEXT_TOKENS = 2048;
    /** Hard cap on estimated prompt tokens. */
    static final int PROMPT_TOKENS = 1500;
    /** Tokens always left for her reply. */
    static final int REPLY_RESERVE = 500;
    /** Slack for chat-template markers. */
    static final int SAFETY = 48;
    static final String CUT_MARK = "\n[… cut to fit the model's context …]\n";

    /** Prompt budget for a reply capped at {@code maxTokens}. */
    static int budget(int maxTokens) {
        int reply = Math.max(maxTokens, REPLY_RESERVE);
        return Math.min(PROMPT_TOKENS, CONTEXT_TOKENS - reply - SAFETY);
    }

    /** Conservative token estimate for {@code text}. */
    static int estimate(String text) {
        if (text == null || text.isEmpty()) return 0;
        int ascii = 0;
        int wide = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c < 0x80) ascii++;
            else wide += c < 0x800 ? 2 : 3;
        }
        // ASCII: ~3 chars per token (above Dolphin/Llama's ~3.8 bytes/token).
        // Non-ASCII can split to one token per byte.
        return (ascii + 2) / 3 + wide;
    }

    static int estimateTurns(List<String[]> turns) {
        int n = 8;
        if (turns == null) return n;
        for (String[] t : turns) {
            if (t == null) continue;
            n += 8;
            if (t.length > 0) n += estimate(t[0]);
            if (t.length > 1) n += estimate(t[1]);
        }
        return n;
    }

    /**
     * Trims {@code turns} (system first when present, newest last) in place
     * to {@code budget} estimated tokens.
     */
    static void fit(List<String[]> turns, int budget) {
        if (turns == null || turns.isEmpty()) return;
        boolean hasSystem = turns.get(0) != null && turns.get(0).length > 0 && "system".equals(turns.get(0)[0]);
        int firstHistory = hasSystem ? 1 : 0;
        // 1. Oldest history, never the newest message.
        while (estimateTurns(turns) > budget && turns.size() - 1 > firstHistory) {
            turns.remove(firstHistory);
        }
        if (estimateTurns(turns) <= budget) return;
        // 2. Memory notes appended to the system turn.
        if (hasSystem) {
            String sys = turns.get(0)[1];
            int at = sys == null ? -1 : sys.indexOf(MemoryLogic.MEM_HEAD);
            if (at > 0) {
                turns.get(0)[1] = sys.substring(0, at).trim();
                if (estimateTurns(turns) <= budget) return;
            }
        }
        // 3. Middle of an over-long newest message.
        String[] last = turns.get(turns.size() - 1);
        if (last == null || last.length < 2 || last[1] == null) return;
        if (hasSystem && turns.size() == 1) return;
        String text = last[1];
        // Everything except the newest text, plus the cut marker.
        int others = estimateTurns(turns) - estimate(text);
        int room = budget - others - estimate(CUT_MARK) - 2;
        int perToken = text.length() == text.getBytes(java.nio.charset.StandardCharsets.UTF_8).length ? 3 : 1;
        int keep = Math.min(text.length() - 1, room * perToken);
        if (room < 16 || keep < 32) {
            // No room left beside the system turn: keep a short head.
            keep = Math.min(text.length() - 1, 32);
        }
        if (keep >= text.length()) return;
        int head = keep * 2 / 3;
        int tail = keep - head;
        if (head > 0 && Character.isHighSurrogate(text.charAt(head - 1))) head--;
        int tailStart = text.length() - tail;
        if (tailStart < text.length() && Character.isLowSurrogate(text.charAt(tailStart))) tailStart++;
        last[1] = text.substring(0, head) + CUT_MARK + text.substring(tailStart);
    }
}
