package com.kokannadian.lillith;

import java.util.Locale;

/**
 * Cheap keyword match for "how's my system / phone / battery" style questions,
 * with a rate limit so repeated asks do not replay the clip. Pure logic.
 */
final class SystemStatusAsk {
    /** Minimum milliseconds between two diagnostics clips. */
    static final long COOLDOWN_MS = 30_000L;

    private long lastMs = Long.MIN_VALUE / 2;

    static boolean matches(String text) {
        if (text == null) return false;
        String s = text.toLowerCase(Locale.ROOT);
        boolean topic = s.contains("system") || s.contains("phone") || s.contains("battery")
                || s.contains("temperature") || s.contains("overheat") || s.contains("how hot");
        boolean ask = s.contains("how") || s.contains("status") || s.contains("check")
                || s.contains("diagnos") || s.contains("?");
        return (topic && ask) || s.contains("system status") || s.contains("diagnostics");
    }

    /** The clip to play for {@code text} at {@code nowMs}, or {@code null}. */
    String clipFor(String text, long nowMs) {
        if (!matches(text) || nowMs - lastMs < COOLDOWN_MS) return null;
        lastMs = nowMs;
        return SystemStatus.CLIP_DIAGNOSTICS;
    }
}
