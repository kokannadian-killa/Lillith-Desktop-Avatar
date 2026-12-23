package com.kokannadian.lillith;

import android.app.ActivityManager;
import android.content.Context;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.List;

/**
 * On-device llama.cpp (liblillith_llm.so, android/llm). Fully local: it only
 * opens a GGUF file already in app storage (picked by the user, or downloaded
 * and SHA-256-checked earlier by the model downloader). No network of any kind, and
 * nothing here calls the downloader: chat text never leaves the phone.
 * Unmoderated by design: there is no filter or refusal layer in the app; the
 * persona's own hard limit (adults only) lives in the system prompt.
 */
final class LocalLlm {
    static {
        System.loadLibrary("lillith_llm");
    }

    private static native String nCheck(String path);
    private static native long nLoad(String path, int nCtx, int nThreads);
    private static native void nFree(long h);
    private static native byte[] nTemplate(long h);
    private static native void nStop(long h);
    private static native int nChat(long h, byte[] prompt, byte[] systemPrefix, int maxTokens,
                                    float temp, float topP, int topK, float repeatPenalty, int seed,
                                    TokenSink sink);

    /** Called from the generating thread with each raw piece; return false to stop. */
    interface TokenSink {
        boolean onToken(byte[] piece);
    }

    /** Receives the reply as it grows (generating thread). Return false to stop. */
    interface Stream {
        boolean onText(String soFar);
    }

    /** Couldn't load: {@link #getMessage()} says why, in words for the user. */
    static final class LoadFailure extends Exception {
        LoadFailure(String m) {
            super(m);
        }
    }


    private static LocalLlm instance;
    private static String instancePath;
    private static int instanceThreads;
    private static volatile long current; // handle being used by chat(), for stop()
    private static volatile boolean stopAsked;

    private final long handle;
    private final ChatTemplate.Style style;
    final int nCtx;

    private LocalLlm(long handle, ChatTemplate.Style style, int nCtx) {
        this.handle = handle;
        this.style = style;
        this.nCtx = nCtx;
    }

    static long availRam(Context c) {
        try {
            ActivityManager am = c.getSystemService(ActivityManager.class);
            ActivityManager.MemoryInfo mi = new ActivityManager.MemoryInfo();
            am.getMemoryInfo(mi);
            return mi.availMem;
        } catch (RuntimeException e) {
            return 0;
        }
    }

    static long totalRam(Context c) {
        try {
            ActivityManager am = c.getSystemService(ActivityManager.class);
            ActivityManager.MemoryInfo mi = new ActivityManager.MemoryInfo();
            am.getMemoryInfo(mi);
            return mi.totalMem;
        } catch (RuntimeException e) {
            return 0;
        }
    }

    static synchronized boolean loaded(String path) {
        return instance != null && path.equals(instancePath);
    }

    /** Frees the loaded model (next chat loads it again with the current model file). */
    static synchronized void unload() {
        if (instance != null) nFree(instance.handle);
        instance = null;
        instancePath = null;
    }

    /**
     * True when the app died while loading {@code path} last time (marker
     * left in Prefs): almost always the phone running out of memory.
     */
    static boolean diedLoading(Context c, String path) {
        return path != null && path.equals(Prefs.get(c).getString(Prefs.KEY_MODEL_LOADING, null));
    }

    /**
     * Loads (or reuses) the model at {@code path} with the model file's ctx
     * and threads (a change reloads it). Blocking: call off the UI thread.
     */
    static synchronized LocalLlm get(Context c, String path, ModelConfig cfg) throws LoadFailure {
        File f = new File(path);
        long ram = totalRam(c);
        int ctx = cfg.effectiveCtx(f.length(), ram);
        int threads = cfg.effectiveThreads(Runtime.getRuntime().availableProcessors());
        if (instance != null && path.equals(instancePath) && instance.nCtx == ctx && instanceThreads == threads) {
            return instance;
        }
        unload();
        String bad = nCheck(path);
        if (bad != null) {
            throw new LoadFailure(f.getName() + " isn't a usable GGUF: " + bad
                    + ". Delete it and download it again (Model button).");
        }
        long avail = availRam(c);
        if (avail > 0 && f.length() > avail + (3L << 29)) {
            throw new LoadFailure(String.format(java.util.Locale.US,
                    "Only %.1f GB of memory is free right now and %s needs about %.1f GB. Close other apps "
                            + "and try again, or use the 3B model (Model button).",
                    avail / 1e9, f.getName(), f.length() / 1e9));
        }
        if (LlmConfig.tooBig(f.length(), ram)) {
            throw new LoadFailure(String.format(java.util.Locale.US,
                    "%s (%.1f GB) is too big for this phone's %.1f GB of RAM. Download the 3B model instead "
                            + "(Model button).", f.getName(), f.length() / 1e9, ram / 1e9));
        }
        // marker first (commit: on disk before a possible low-memory kill)
        Prefs.get(c).edit().putString(Prefs.KEY_MODEL_LOADING, path).commit();
        long h;
        try {
            h = nLoad(path, ctx, threads);
        } catch (OutOfMemoryError e) {
            h = 0;
        } finally {
            Prefs.get(c).edit().remove(Prefs.KEY_MODEL_LOADING).commit();
        }
        if (h == 0) {
            throw new LoadFailure(f.getName() + " wouldn't load: the phone is probably out of memory, or it "
                    + "isn't a valid GGUF. Close other apps, or download the smaller 3B model (Model button).");
        }
        byte[] t = nTemplate(h);
        ChatTemplate.Style style = ChatTemplate.detect(t == null ? null : new String(t, StandardCharsets.UTF_8));
        android.util.Log.i("LillithLLM", "chat model loaded: " + f.getName() + " ctx=" + ctx + " template=" + style);
        instance = new LocalLlm(h, style, ctx);
        instancePath = path;
        instanceThreads = threads;
        return instance;
    }

    /** Null if {@code path} is a complete, loadable GGUF (header + every tensor in bounds), else why not. */
    static String check(String path) {
        return nCheck(path);
    }

    /** A background load is running. */
    static volatile boolean loading;
    /** Why the last background load failed (null = fine / not tried). */
    static volatile String loadError;

    /**
     * App start (LillithApp) and chat open: load the active model with the
     * active model file in the background, so it's ready before the first
     * message and survives restarts. Skipped when the last start died loading
     * it (out of memory): that is written to crash.log and chat explains it.
     * {@code done} (any thread, may be null) gets the error or null.
     */
    static void preload(Context c, java.util.function.Consumer<String> done) {
        final Context app = c.getApplicationContext();
        String path = Prefs.modelPath(app);
        if (path == null || !new File(path).isFile() || loading) return;
        if (diedLoading(app, path)) {
            Prefs.get(app).edit().remove(Prefs.KEY_MODEL_LOADING).apply();
            loadError = "Last time my mind (" + new File(path).getName() + ") was too big to load and the phone "
                    + "shut me down. Close other apps and send me a message to try again, or tap Model and "
                    + "switch to the smaller 3B.";
            CrashLog.append(app, "The app died while loading the chat model " + new File(path).getName()
                    + " (most likely out of memory); auto-load skipped once.");
            if (done != null) done.accept(loadError);
            return;
        }
        loading = true;
        new Thread(() -> {
            String err = null;
            try {
                get(app, path, ModelConfig.active(app));
            } catch (LoadFailure e) {
                err = e.getMessage();
            } catch (Throwable e) {
                err = CrashLog.caught(app, "chat model load", e);
            }
            loadError = err;
            loading = false;
            if (done != null) done.accept(err);
        }, "lillith-llm-load").start();
    }

    /** Stops the reply in progress (any thread). */
    static void stop() {
        stopAsked = true;
        long h = current;
        if (h != 0) nStop(h);
    }

    /** Outcome of {@link #chat}. */
    static final class Reply {
        final String text;
        final boolean stopped, failed;
        final String why;

        Reply(String text, boolean stopped, boolean failed, String why) {
            this.text = text;
            this.stopped = stopped;
            this.failed = failed;
            this.why = why;
        }
    }

    /**
     * One reply for the chat so far (role/content pairs, system first),
     * streamed into {@code stream}. Blocking.
     */
    synchronized Reply chat(List<String[]> turns, ModelConfig cfg, Stream stream) {
        byte[] prompt = ChatTemplate.render(style, turns).getBytes(StandardCharsets.UTF_8);
        String sys = ChatTemplate.systemPrefix(style, turns);
        final StringBuilder out = new StringBuilder();
        final ChatTemplate.Utf8Stream utf8 = new ChatTemplate.Utf8Stream();
        final boolean[] stopped = {false};
        stopAsked = false;
        current = handle;
        int rc;
        try {
            rc = nChat(handle, prompt, sys == null ? null : sys.getBytes(StandardCharsets.UTF_8), cfg.maxTokens,
                    cfg.temperature, cfg.topP, cfg.topK, cfg.repeatPenalty,
                    (int) (System.nanoTime() & 0x7fffffff), piece -> {
                        out.append(utf8.add(piece));
                        boolean more = stream == null || stream.onText(out.toString());
                        if (!more) stopped[0] = true;
                        return more;
                    });
        } finally {
            current = 0;
        }
        out.append(utf8.flush());
        if (stopAsked) stopped[0] = true;
        String text = out.toString().trim();
        switch (rc) {
            case 0:
                return new Reply(text, stopped[0], false, null);
            case 1:
                return new Reply(text, false, true, "the chat no longer fits the model's memory; start a new chat");
            case 2:
                return new Reply(text, false, true,
                        "the phone ran out of memory mid-reply; close other apps or use the 3B model");
            default:
                return new Reply(text, false, true, "the model rejected the request (" + rc + ")");
        }
    }
}
