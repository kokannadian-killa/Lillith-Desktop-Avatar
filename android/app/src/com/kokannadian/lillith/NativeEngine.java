package com.kokannadian.lillith;

import java.nio.ByteBuffer;

/** JNI bridge to liblillith_android.so (android/rust): brain + animator + clips. */
final class NativeEngine {
    static {
        System.loadLibrary("lillith_android");
    }

    static final int TOUCH_DOWN = 0, TOUCH_UP = 1, TOUCH_MOVE = 2, TOUCH_CANCEL = 3;
    static final int REQ_OPEN_CHAT = 1, REQ_MENU = 2, REQ_QUIT = 4;

    private NativeEngine() {}

    static native long nCreate(String manifest, float density, float size, String configToml, long seed);
    static native void nDestroy(long h);
    static native void nSetScreen(long h, int w, int hgt);
    static native boolean nTick(long h, float dt);
    /** out = [width, height, left, top] in screen px. */
    static native void nGeometry(long h, int[] out);
    static native boolean nCopyPixels(long h, ByteBuffer directBuffer);
    static native boolean nTouch(long h, int phase, float screenX, float screenY);
    static native int nTakeRequests(long h);
    static native byte[] nTakeSay(long h);
    static native boolean nReact(long h, String clip);
    /** Pins one clip as her looping pose; null/"" = automatic. False for an unknown name. */
    static native boolean nSetPinned(long h, String clip);
    /** Applies the outfit setting (auto / off / outfit id); returns the outfit worn ("" = base). */
    static native byte[] nSetOutfit(long h, String setting);
    /** The outfits she can wear: "id TAB name TAB 1|0" per line (UTF-8). */
    static native byte[] nOutfits(long h);
    /** The clips she can play now, one name per line (UTF-8). */
    static native byte[] nClipNames(long h);
    /** The clip on screen now and whether she is asleep: "<clip>\t0|1" (UTF-8). */
    static native byte[] nCurrentClip(long h);
    static native byte[] nSystemPrompt();
    /** Rust panic hook: appends panics (with a timestamp) to {@code path}, see {@link CrashLog}. */
    static native void nInstallCrashLog(String path);

    static void installCrashLog(String path) {
        nInstallCrashLog(path);
    }
}
