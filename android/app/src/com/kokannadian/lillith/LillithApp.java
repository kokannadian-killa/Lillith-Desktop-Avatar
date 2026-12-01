package com.kokannadian.lillith;

import android.app.Application;

/** Installs the crash log before any activity or the overlay service runs. */
public final class LillithApp extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        CrashLog.install(this);
    }
}
