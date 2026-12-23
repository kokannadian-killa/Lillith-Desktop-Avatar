package com.kokannadian.lillith;

/**
 * JNI declarations for Lillith's on-phone memory (liblillith_android.so, android/rust).
 * All byte[] results are UTF-8. Every call must run off the main thread; {@link MemoryStore}
 * owns the handle and does that. Use the safe wrappers below: a missing library, a missing
 * symbol (an older .so) or a failure inside the engine comes back as a failure value, never
 * as an exception, so memory can never break chat.
 */
final class NativeMemory {
    static final boolean LOADED;
    static {
        boolean ok;
        try {
            System.loadLibrary("lillith_android");
            ok = true;
        } catch (Throwable t) {
            ok = false;
        }
        LOADED = ok;
    }

    private NativeMemory() {}

    /** Opens (creates) the memory DB at dbPath. Returns a handle, 0 on failure. */
    static native long nOpen(String dbPath);
    static native void nClose(long h);
    /** Context text for the prompt, "" when nothing relevant. */
    static native byte[] nRecall(long h, String userText, int maxChars);
    /** Learns from one finished turn. */
    static native void nLearn(long h, String userText, String replyText);
    /** "" when not a memory command; else JSON {"reply":"...","confirm":null|{"id","title","detail"}}. */
    static native byte[] nCommand(long h, String userText);
    /** JSON {"ok":bool,"message":"..."}. Only from a tap on the confirmation card. */
    static native byte[] nConfirm(long h, String confirmId);
    /** JSON array of {"id","kind","label","detail","strength","last_seen_ms"}. */
    static native byte[] nList(long h, String kind, int limit);
    /** JSON {"ok":bool,"message":"..."}. Only after a tap confirmation. */
    static native byte[] nForget(long h, long id);
    /** JSON {"ok":bool,"message":"..."}. */
    static native byte[] nAddNote(long h, String text, String sourceLabel);
    /** JSON {"ok":bool,"message":"..."}. */
    static native byte[] nCompact(long h);
    /** JSON {"nodes":n,"events":n,"notes":n,"db_bytes":n}. */
    static native byte[] nStats(long h);

    private static String utf8(byte[] b) {
        return b == null ? "" : new String(b, java.nio.charset.StandardCharsets.UTF_8);
    }

    static long open(String dbPath) {
        if (!LOADED) return 0;
        try {
            return nOpen(dbPath);
        } catch (Throwable t) {
            return 0;
        }
    }

    static void close(long h) {
        if (!LOADED || h == 0) return;
        try {
            nClose(h);
        } catch (Throwable ignored) {
        }
    }

    static String recall(long h, String userText, int maxChars) {
        if (!LOADED || h == 0) return "";
        try {
            return utf8(nRecall(h, userText, maxChars));
        } catch (Throwable t) {
            return "";
        }
    }

    static void learn(long h, String userText, String replyText) {
        if (!LOADED || h == 0) return;
        try {
            nLearn(h, userText, replyText);
        } catch (Throwable ignored) {
        }
    }

    /** null when the engine failed (treat as "not a command"). */
    static String command(long h, String userText) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nCommand(h, userText));
        } catch (Throwable t) {
            return null;
        }
    }

    static String confirm(long h, String confirmId) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nConfirm(h, confirmId));
        } catch (Throwable t) {
            return null;
        }
    }

    static String list(long h, String kind, int limit) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nList(h, kind, limit));
        } catch (Throwable t) {
            return null;
        }
    }

    static String forget(long h, long id) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nForget(h, id));
        } catch (Throwable t) {
            return null;
        }
    }

    static String addNote(long h, String text, String sourceLabel) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nAddNote(h, text, sourceLabel));
        } catch (Throwable t) {
            return null;
        }
    }

    static String compact(long h) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nCompact(h));
        } catch (Throwable t) {
            return null;
        }
    }

    static String stats(long h) {
        if (!LOADED || h == 0) return null;
        try {
            return utf8(nStats(h));
        } catch (Throwable t) {
            return null;
        }
    }
}
