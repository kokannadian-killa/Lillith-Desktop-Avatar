package com.kokannadian.lillith;

/** Context size and thread count for the on-device model (plain Java, host-tested). */
final class LlmConfig {
    private LlmConfig() {}

    /**
     * Threads: big cores only. On an 8-core phone (S23 Ultra: 1 X3 + 2 A715
     * + 2 A710 + 3 A510) 5 threads skip the little A510s that would hold
     * every token back.
     */
    static int threads(int cores) {
        return Math.max(2, Math.min(5, cores - 3));
    }

    /**
     * Context: 4096 tokens (about 12 turns plus the persona) when the phone
     * has room for the weights + KV cache + the rest of Android; 2048 when RAM
     * is tight. 8B Q4_0 at 4096 = 4.7 GB weights + ~0.5 GB KV; fine on 12 GB.
     */
    static int contextFor(long modelBytes, long totalRam) {
        if (totalRam <= 0) return 2048;
        return totalRam >= modelBytes + (5L << 30) ? 4096 : 2048;
    }

    /** True when the weights alone leave too little RAM: loading would get the app killed. */
    static boolean tooBig(long modelBytes, long totalRam) {
        return totalRam > 0 && modelBytes + (2L << 30) > totalRam;
    }
}
