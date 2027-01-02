package com.kokannadian.lillith;

/** Context size and thread count for the on-device model (plain Java, host-tested). */
final class LlmConfig {
    private LlmConfig() {}

    /**
     * Threads: performance cores only, capped at 4. On an 8-core phone (S23 Ultra:
     * 1 X3 + 2 A715 + 2 A710 + 3 A510) 4 threads keep token generation fast without
     * starving the UI/audio threads or hitting thermal throttling as quickly.
     */
    static int threads(int cores) {
        return Math.max(2, Math.min(4, cores - 3));
    }

    /**
     * Context: 2048 tokens, matching {@link PromptBudget#CONTEXT_TOKENS} for
     * fast prompt prefill and lower KV-cache RAM use across all phones.
     */
    static int contextFor(long modelBytes, long totalRam) {
        return PromptBudget.CONTEXT_TOKENS;
    }

    /** True when the weights alone leave too little RAM: loading would get the app killed. */
    static boolean tooBig(long modelBytes, long totalRam) {
        return totalRam > 0 && modelBytes + (2L << 30) > totalRam;
    }
}
