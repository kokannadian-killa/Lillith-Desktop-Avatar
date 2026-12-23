package com.kokannadian.lillith;

import android.content.Context;

/** Setup toggle for the on-device system-status feed (chat context + reactions). */
final class SystemStatusPrefs {
    static final String KEY_ENABLED = "sysstatus_enabled";

    private SystemStatusPrefs() {}

    /**
     * On by default: a sticky battery intent plus one PowerManager call,
     * so this is not a costly sensor poll.
     */
    static boolean enabled(Context c) {
        return Prefs.get(c).getBoolean(KEY_ENABLED, true);
    }

    static void setEnabled(Context c, boolean on) {
        Prefs.get(c).edit().putBoolean(KEY_ENABLED, on).apply();
    }
}
