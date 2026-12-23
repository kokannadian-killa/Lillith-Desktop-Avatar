package com.kokannadian.lillith;

import android.app.Activity;
import android.app.Application;
import android.os.Bundle;

/** Feeds {@link TapThroughTracker#GLOBAL} from process start (registered by {@link LillithApp}). */
final class TapThroughActivities implements Application.ActivityLifecycleCallbacks {
    private TapThroughActivities() {}

    static void track(Application app) {
        app.registerActivityLifecycleCallbacks(new TapThroughActivities());
    }

    @Override public void onActivityResumed(Activity a) {
        TapThroughTracker.GLOBAL.resumed(a, a instanceof ChatActivity, a.isInMultiWindowMode());
        watchIme(a);
        TapThroughTracker.changed();
    }

    @Override public void onActivityPaused(Activity a) {
        kb.remove(a);
        TapThroughTracker.GLOBAL.paused(a);
        TapThroughTracker.changed();
    }

    @Override public void onActivityDestroyed(Activity a) {
        TapThroughTracker.GLOBAL.paused(a);
        TapThroughTracker.changed();
    }

    /**
     * Our own screens: read the keyboard from the activity window's ime() insets (API 30+), or from
     * its visible-frame height change on older versions. Never reads text.
     */
    private static void watchIme(Activity a) {
        try {
            final android.view.View decor = a.getWindow().getDecorView();
            if (android.os.Build.VERSION.SDK_INT >= 30) {
                decor.setOnApplyWindowInsetsListener((v, insets) -> {
                    int ime = insets.getInsets(android.view.WindowInsets.Type.ime()).bottom;
                    ownKeyboard(a, ime >= (int) (48 * v.getResources().getDisplayMetrics().density));
                    return v.onApplyWindowInsets(insets);
                });
            } else {
                decor.getViewTreeObserver().addOnGlobalLayoutListener(() -> {
                    android.graphics.Rect r = new android.graphics.Rect();
                    decor.getWindowVisibleDisplayFrame(r);
                    int full = decor.getRootView().getHeight();
                    ownKeyboard(a, TapThroughPolicy.heightSuggestsKeyboard(r.height(), full, full));
                });
            }
        } catch (RuntimeException ignored) {
        }
    }

    private static final java.util.Set<Activity> kb = java.util.Collections.newSetFromMap(new java.util.IdentityHashMap<>());

    private static void ownKeyboard(Activity a, boolean up) {
        boolean before = !kb.isEmpty();
        if (up) kb.add(a); else kb.remove(a);
        if (before != !kb.isEmpty()) TapThroughTracker.changed();
    }

    static boolean ownKeyboardUp() {
        for (Activity a : kb) {
            if (!a.isFinishing() && !a.isDestroyed()) return true;
        }
        return false;
    }

    @Override public void onActivityCreated(Activity a, Bundle b) {}
    @Override public void onActivityStarted(Activity a) {}
    @Override public void onActivityStopped(Activity a) {}
    @Override public void onActivitySaveInstanceState(Activity a, Bundle b) {}
}
