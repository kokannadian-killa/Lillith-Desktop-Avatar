package com.kokannadian.lillith;

import android.content.Context;

import java.io.File;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

/**
 * Process-wide wrapper around Lillith's on-phone memory. One background thread owns the engine
 * handle, so every native call runs off the main thread and calls are serialised. The DB lives in
 * the app's private files dir (files/memory/memory.db). Any failure (no library, no DB, timeout)
 * turns into an empty / failed result: chat never waits on or breaks because of memory.
 * Memory is on by default ({@link Prefs#KEY_MEMORY}); forget stays available when it is off.
 */
final class MemoryStore {
    static final long WAIT_MS = 1500;

    interface Done<T> {
        void done(T result);
    }

    private static final ExecutorService EXEC = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "lillith-memory");
        t.setDaemon(true);
        return t;
    });
    private static long handle;
    private static boolean openTried;
    private static Context appCtx;

    private MemoryStore() {}

    static boolean enabled(Context c) {
        return Prefs.get(c).getBoolean(Prefs.KEY_MEMORY, true);
    }

    static void setEnabled(Context c, boolean on) {
        Prefs.get(c).edit().putBoolean(Prefs.KEY_MEMORY, on).apply();
        audit(c, "memory " + (on ? "turned on" : "turned off"));
    }

    static File dbFile(Context c) {
        return new File(new File(c.getFilesDir(), "memory"), "memory.db");
    }

    /** App-private audit line (the crash log file, which Setup can share). Never throws. */
    static void audit(Context c, String line) {
        try {
            CrashLog.append(c, "AUDIT memory: " + line);
        } catch (Throwable ignored) {
        }
    }

    /** Memory thread only. */
    private static long h() {
        if (handle == 0 && !openTried && appCtx != null) {
            openTried = true;
            File f = dbFile(appCtx);
            File dir = f.getParentFile();
            if (dir != null && (dir.isDirectory() || dir.mkdirs())) {
                handle = NativeMemory.open(f.getAbsolutePath());
            }
        }
        return handle;
    }

    private static void init(Context c) {
        if (appCtx == null) appCtx = c.getApplicationContext() != null ? c.getApplicationContext() : c;
    }

    interface Job<T> {
        T run(long h);
    }

    /** Runs on the memory thread and waits at most WAIT_MS; fallback on any failure. */
    private static <T> T call(Context c, Job<T> job, T fallback) {
        init(c);
        try {
            Future<T> f = EXEC.submit(() -> {
                long h = h();
                return h == 0 ? fallback : job.run(h);
            });
            T r = f.get(WAIT_MS, TimeUnit.MILLISECONDS);
            return r == null ? fallback : r;
        } catch (Throwable t) {
            return fallback;
        }
    }

    /** Background: runs later on the memory thread, result ignored. */
    private static void post(Context c, Job<?> job) {
        init(c);
        try {
            EXEC.execute(() -> {
                try {
                    long h = h();
                    if (h != 0) job.run(h);
                } catch (Throwable ignored) {
                }
            });
        } catch (Throwable ignored) {
        }
    }

    /** UI thread: runs job on the memory thread and delivers the result on the main thread. */
    static <T> void async(Context c, Job<T> job, T fallback, Done<T> done) {
        init(c);
        final Context app = appCtx;
        try {
            EXEC.execute(() -> {
                T r = fallback;
                try {
                    long h = h();
                    if (h != 0) {
                        T x = job.run(h);
                        if (x != null) r = x;
                    }
                } catch (Throwable ignored) {
                }
                final T res = r;
                new android.os.Handler(android.os.Looper.getMainLooper()).post(() -> done.done(res));
            });
        } catch (Throwable t) {
            done.done(fallback);
        }
        if (app == null) return;
    }

    private static Context backendCtx;

    /** Backend for {@link MemoryLogic#route}, used from the chat worker thread. */
    static MemoryLogic.Backend backend(Context c) {
        backendCtx = c;
        return new MemoryLogic.Backend() {
            @Override public String command(String t) { return call(backendCtx, h -> NativeMemory.command(h, t), null); }
            @Override public String recall(String t, int n) { return call(backendCtx, h -> NativeMemory.recall(h, t, n), ""); }
            @Override public void learn(String u, String r) { post(backendCtx, h -> { NativeMemory.learn(h, u, r); return null; }); }
        };
    }

    /** Chat worker thread: recalled text for this message, "" when off or unavailable. */
    static String recall(Context c, String userText, int maxChars) {
        if (maxChars <= 0 || !enabled(c)) return "";
        return call(c, h -> NativeMemory.recall(h, userText, maxChars), "");
    }

    /** After a completed reply; never blocks the caller. */
    static void learn(Context c, String userText, String reply) {
        if (!enabled(c) || reply == null || reply.trim().isEmpty()) return;
        post(c, h -> { NativeMemory.learn(h, userText, reply); return null; });
    }

    /** Tap on a confirmation card only. */
    static void confirm(Context c, String id, Done<String> done) {
        async(c, h -> NativeMemory.confirm(h, id), null, r -> {
            audit(c, "confirmed deletion " + id + ": " + (MemoryLogic.resultOk(r) ? "ok" : "failed"));
            done.done(MemoryLogic.resultMessage(r, "Memory isn't available right now; nothing was changed."));
        });
    }

    static void list(Context c, Done<String> done) {
        async(c, h -> NativeMemory.list(h, "", 500), null, done::done);
    }

    /** Tap confirmation only. */
    static void forget(Context c, long id, Done<String> done) {
        async(c, h -> NativeMemory.forget(h, id), null, r -> {
            audit(c, "forgot item " + id + ": " + (MemoryLogic.resultOk(r) ? "ok" : "failed"));
            done.done(MemoryLogic.resultMessage(r, "Memory isn't available right now; nothing was changed."));
        });
    }

    static void addNote(Context c, String text, String source, Done<String> done) {
        async(c, h -> NativeMemory.addNote(h, text, source), null, r -> {
            audit(c, "saved a note from " + source + ": " + (MemoryLogic.resultOk(r) ? "ok" : "failed"));
            done.done(MemoryLogic.resultMessage(r, "Memory isn't available right now; the note wasn't saved."));
        });
    }

    static void stats(Context c, Done<String> done) {
        async(c, h -> NativeMemory.stats(h), null, done::done);
    }

    /** Idle compaction, at most once a day. Runs on the memory thread. */
    static void compactIfDue(Context c, boolean generating, boolean chatOpen) {
        long last = Prefs.get(c).getLong(Prefs.KEY_MEMORY_COMPACT_MS, 0);
        if (!MemoryLogic.compactDue(System.currentTimeMillis(), last, generating, chatOpen, enabled(c))) return;
        Prefs.get(c).edit().putLong(Prefs.KEY_MEMORY_COMPACT_MS, System.currentTimeMillis()).apply();
        post(c, h -> {
            String r = NativeMemory.compact(h);
            audit(c, "idle compaction: " + (MemoryLogic.resultOk(r) ? "ok" : "failed"));
            return null;
        });
    }

    static String statsLine(String json) {
        java.util.Map<String, Object> m = MemoryJson.object(MemoryJson.parse(json));
        if (m == null) return "Memory isn't available right now.";
        long bytes = MemoryJson.num(m, "db_bytes", 0);
        return MemoryJson.num(m, "nodes", 0) + " things, " + MemoryJson.num(m, "events", 0) + " events, "
                + MemoryJson.num(m, "notes", 0) + " notes · " + (bytes / 1024) + " KB on this phone";
    }

    static List<MemoryLogic.Item> items(String json) {
        return MemoryLogic.parseList(json);
    }
}
