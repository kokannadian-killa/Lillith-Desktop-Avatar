package com.kokannadian.lillith;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.PixelFormat;
import android.hardware.input.InputManager;
import android.os.Build;
import android.os.Handler;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;

/**
 * Lets taps go straight through Lillith's floating window while the on-screen keyboard is up (in
 * any app) or while her chat is open, when the Setup switch is on (default). Owns the keyboard
 * sensor window, the activity tracking and the debounce; applies {@link TapThroughPolicy} to her
 * window through {@link Host}. No permission, no accessibility service, no polling: it only reacts
 * to inset / layout changes and lifecycle callbacks. It never reads typed text or which app is open.
 */
final class TapThrough implements
        SharedPreferences.OnSharedPreferenceChangeListener {
    interface Host {
        /** Main thread. */
        void applyTapThrough(TapThroughPolicy.Decision d);
        /** Main thread: is a press or drag on her in progress? */
        boolean touchInProgress();
    }

    private final OverlayService svc;
    private final Host host;
    private final Handler main;
    private final TapThroughTracker tracker = TapThroughTracker.GLOBAL;
    private final Runnable listener = () -> schedule(0);
    private View sensor;
    private WindowManager wm;
    private boolean keyboard;
    private boolean started;
    private TapThroughPolicy.Decision applied;
    private int sensorMaxHeight;
    private int sensorOrientation;
    /** Set once the sensor gets a non-zero ime inset, so the height fallback doesn't fight insets. */
    private boolean imeReported;

    private final Runnable recompute = this::recomputeNow;
    private Runnable pending;

    TapThrough(OverlayService svc, Host host, Handler main) {
        this.svc = svc;
        this.host = host;
        this.main = main;
    }

    static boolean enabled(Context c) {
        return Prefs.get(c).getBoolean(Prefs.KEY_TAP_THROUGH, true);
    }

    void start() {
        if (started) return;
        started = true;
        wm = svc.getSystemService(WindowManager.class);
        TapThroughTracker.listen(listener);
        Prefs.get(svc).registerOnSharedPreferenceChangeListener(this);
        addSensor();
        schedule(0);
    }

    void stop() {
        if (!started) return;
        started = false;
        TapThroughTracker.unlisten(listener);
        Prefs.get(svc).unregisterOnSharedPreferenceChangeListener(this);
        main.removeCallbacks(recompute);
        if (pending != null) main.removeCallbacks(pending);
        if (sensor != null && sensor.getParent() != null) {
            try {
                wm.removeView(sensor);
            } catch (RuntimeException ignored) {
            }
        }
        sensor = null;
    }

    /** Her window was re-created or the screen rotated: re-evaluate soon. */
    void refresh() {
        schedule(OFF_DELAY());
    }

    private static long OFF_DELAY() {
        return TapThroughPolicy.OFF_DELAY_MS;
    }

    // ---- keyboard sensor window ----

    private void addSensor() {
        try {
            View v = new View(svc);
            WindowManager.LayoutParams p = new WindowManager.LayoutParams(
                    WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT,
                    WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                            | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
                            | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                    PixelFormat.TRANSLUCENT);
            p.gravity = Gravity.TOP | Gravity.START;
            p.alpha = 0f; // invisible, and it can never block a touch
            p.setTitle("Lillith keyboard sensor");
            if (Build.VERSION.SDK_INT >= 30) {
                v.setOnApplyWindowInsetsListener((view, insets) -> {
                    android.graphics.Insets ime = insets.getInsets(WindowInsets.Type.ime());
                    boolean vis = insets.isVisible(WindowInsets.Type.ime());
                    if (ime.bottom > 0) imeReported = true;
                    int min = dp(48);
                    setKeyboard(TapThroughPolicy.imeVisible(vis, ime.bottom, min) || heightKeyboard(view));
                    return insets;
                });
            }
            v.addOnLayoutChangeListener((view, l, t, r2, b, ol, ot, or2, ob) -> {
                // Height fallback on every version: covers API < 30 and devices that don't send ime insets here.
                boolean h = heightKeyboard(view);
                if (Build.VERSION.SDK_INT < 30 || h || !imeReported) setKeyboard(h);
            });
            wm.addView(v, p);
            sensor = v;
        } catch (RuntimeException e) {
            sensor = null; // no sensor: chat detection still works
        }
    }

    private int dp(int v) {
        return (int) (v * svc.getResources().getDisplayMetrics().density);
    }

    private boolean heightKeyboard(View v) {
        int orient = svc.getResources().getConfiguration().orientation;
        int h = v.getHeight();
        if (orient != sensorOrientation) {
            sensorOrientation = orient;
            sensorMaxHeight = 0;
        }
        if (h > sensorMaxHeight) sensorMaxHeight = h;
        int screen = svc.getResources().getDisplayMetrics().heightPixels;
        return TapThroughPolicy.heightSuggestsKeyboard(h, sensorMaxHeight, screen);
    }

    private void setKeyboard(boolean up) {
        if (keyboard == up) return;
        keyboard = up;
        schedule(up ? TapThroughPolicy.ON_DELAY_MS : TapThroughPolicy.OFF_DELAY_MS);
    }

    // ---- decision ----

    private void schedule(long delay) {
        main.removeCallbacks(recompute);
        main.postDelayed(recompute, delay);
    }

    private void recomputeNow() {
        if (!started) return;
        TapThroughPolicy.Decision want = TapThroughPolicy.decide(enabled(svc), keyboard || TapThroughActivities.ownKeyboardUp(), tracker.chatActive(),
                Build.VERSION.SDK_INT, tracker.overOwnApp(), maxOpacity(), host.touchInProgress());
        boolean wasPass = applied != null && !applied.touchable;
        boolean turnOn = !want.touchable && !wasPass;
        boolean turnOff = want.touchable && wasPass;
        if (pending != null) {
            main.removeCallbacks(pending);
            pending = null;
        }
        if (turnOn || turnOff) {
            // Debounce both edges so the keyboard animation / rotation doesn't flicker her.
            final boolean on = turnOn;
            pending = () -> {
                pending = null;
                TapThroughPolicy.Decision d = TapThroughPolicy.decide(enabled(svc), keyboard || TapThroughActivities.ownKeyboardUp(), tracker.chatActive(),
                        Build.VERSION.SDK_INT, tracker.overOwnApp(), maxOpacity(), host.touchInProgress());
                if ((!d.touchable) == on) apply(d);
            };
            main.postDelayed(pending, on ? TapThroughPolicy.ON_DELAY_MS : TapThroughPolicy.OFF_DELAY_MS);
            return;
        }
        apply(want);
    }

    private void apply(TapThroughPolicy.Decision d) {
        if (d.sameLook(applied) && !d.cancelTouch) return;
        applied = d;
        host.applyTapThrough(d);
    }

    private float maxOpacity() {
        if (Build.VERSION.SDK_INT < 31) return 1f;
        try {
            InputManager im = svc.getSystemService(InputManager.class);
            return im == null ? 0.8f : im.getMaximumObscuringOpacityForTouch();
        } catch (RuntimeException e) {
            return 0.8f;
        }
    }

    boolean bubbleAllowed() {
        return applied == null || applied.bubbleAllowed;
    }

    // ---- lifecycle ----

    @Override
    public void onSharedPreferenceChanged(SharedPreferences p, String key) {
        if (Prefs.KEY_TAP_THROUGH.equals(key)) schedule(0);
    }
}
