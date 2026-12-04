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

    private static native long nLoad(String path, int nCtx, int nThreads);
    private static native void nFree(long h);
    private static native byte[] nTemplate(long h);
    private static native void nStop(long h);
    private static native int nChat(long h, byte[] prompt, byte[] systemPrefix, int maxTokens,
                                    float temp, float topP, int seed, TokenSink sink);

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

    /** Desktop Modelfile sampling (lillith-setup LILY_TEMPERATURE / LILY_TOP_P). */
    static final float TEMPERATURE = 0.95f, TOP_P = 0.95f;
    /** Reply cap, same as the desktop (LILY_NUM_PREDICT): short, punchy lines. */
    static final int MAX_TOKENS = 160;

    private static LocalLlm instance;
    private static String instancePath;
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

    /**
     * True when the app died while loading {@code path} last time (marker
     * left in Prefs): almost always the phone running out of memory.
     */
    static boolean diedLoading(Context c, String path) {
        return path != null && path.equals(Prefs.get(c).getString(Prefs.KEY_MODEL_LOADING, null));
    }

    /** Loads (or reuses) the model at {@code path}. Blocking: call off the UI thread. */
    static synchronized LocalLlm get(Context c, String path) throws LoadFailure {
        if (instance != null && path.equals(instancePath)) return instance;
        if (instance != null) {
            nFree(instance.handle);
            instance = null;
            instancePath = null;
        }
        File f = new File(path);
        long ram = totalRam(c);
        if (LlmConfig.tooBig(f.length(), ram)) {
            throw new LoadFailure(String.format(java.util.Locale.US,
                    "%s (%.1f GB) is too big for this phone's %.1f GB of RAM. Download the 3B model instead "
                            + "(Model button).", f.getName(), f.length() / 1e9, ram / 1e9));
        }
        int ctx = LlmConfig.contextFor(f.length(), ram);
        // marker first (commit: on disk before a possible low-memory kill)
        Prefs.get(c).edit().putString(Prefs.KEY_MODEL_LOADING, path).commit();
        long h;
        try {
            h = nLoad(path, ctx, LlmConfig.threads(Runtime.getRuntime().availableProcessors()));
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
        return instance;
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
    synchronized Reply chat(List<String[]> turns, int maxTokens, Stream stream) {
        byte[] prompt = ChatTemplate.render(style, turns).getBytes(StandardCharsets.UTF_8);
        String sys = ChatTemplate.systemPrefix(style, turns);
        final StringBuilder out = new StringBuilder();
        final ChatTemplate.Utf8Stream utf8 = new ChatTemplate.Utf8Stream();
        final boolean[] stopped = {false};
        stopAsked = false;
        current = handle;
        int rc;
        try {
            rc = nChat(handle, prompt, sys == null ? null : sys.getBytes(StandardCharsets.UTF_8), maxTokens,
                    TEMPERATURE, TOP_P, (int) (System.nanoTime() & 0x7fffffff), piece -> {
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
