package com.kokannadian.lillith;

import android.app.Application;

/**
 * Installs the crash log before any activity or the overlay service runs,
 * then loads the active chat model + model file in the background (offline).
 */
public final class LillithApp extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        CrashLog.install(this);
        TapThroughActivities.track(this);
        MemoryIdle.install(this);
        try {
            if (Prefs.get(this).getBoolean(Prefs.KEY_SETUP_DONE, false)) LocalLlm.preload(this, null);
        } catch (Throwable e) {
            CrashLog.caught(this, "chat model auto-load", e);
        }
    }
}
