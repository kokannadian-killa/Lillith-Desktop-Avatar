package com.kokannadian.lillith;

import android.app.Activity;
import android.app.Application;
import android.content.Context;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;

/**
 * Idle memory compaction: at most once a day, a short while after none of Lillith's screens is
 * visible, when no reply is being generated and chat isn't open. Uses only the process's own
 * lifecycle callbacks and a main-thread delayed message: no permission, no service, no wakelock.
 * If the process is gone or frozen, it simply runs at a later idle moment.
 */
final class MemoryIdle implements Application.ActivityLifecycleCallbacks {
    static final long DELAY_MS = 60_000;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static int started;
    private static Context app;
    private static final Runnable RUN = () -> {
        if (app == null || started > 0) return;
        MemoryStore.compactIfDue(app, busy(), ChatActivity.chatVisible);
    };

    private MemoryIdle() {}

    static void install(Application a) {
        app = a.getApplicationContext();
        a.registerActivityLifecycleCallbacks(new MemoryIdle());
    }

    static boolean busy() {
        // thinking is private to ChatActivity; busy() is exposed through its history host interface
        return ChatActivity.generating();
    }

    /** Called when chat stops; also covers the overlay-only case after a chat. */
    static void schedule(Context c) {
        if (app == null) app = c.getApplicationContext();
        MAIN.removeCallbacks(RUN);
        MAIN.postDelayed(RUN, DELAY_MS);
    }

    @Override public void onActivityStarted(Activity a) {
        started++;
        MAIN.removeCallbacks(RUN);
    }

    @Override public void onActivityStopped(Activity a) {
        started = Math.max(0, started - 1);
        if (started == 0) schedule(a);
    }

    @Override public void onActivityCreated(Activity a, Bundle b) {}
    @Override public void onActivityResumed(Activity a) {}
    @Override public void onActivityPaused(Activity a) {}
    @Override public void onActivitySaveInstanceState(Activity a, Bundle b) {}
    @Override public void onActivityDestroyed(Activity a) {}
}
