package com.kokannadian.lillith;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.Settings;
import android.util.Log;

import java.util.Locale;

/**
 * Downloads and installs the clip pack ({@link ClipPack}) on first launch as a
 * foreground service, so it keeps going when the screen turns off or Ko
 * switches apps. Holds a partial wake lock and a Wi-Fi lock only while it
 * runs. When the clips are in it (re)starts the avatar (if the overlay
 * permission is granted). Progress is published in static fields that
 * {@link SetupActivity} polls, and in the notification.
 *
 * Only the clip pack is downloaded here: no model, no telemetry.
 */
public final class ClipPackService extends Service {
    private static final String TAG = "lillith_clippack";
    static final String ACTION_PAUSE = "com.kokannadian.lillith.CLIPPACK_PAUSE";
    private static final String CHANNEL = "lillith_clips";
    private static final int NOTE_ID = 7;
    /** Whole-download rounds after the per-piece retries run out (network gone for a while). */
    private static final int ROUNDS = 6;

    static volatile boolean running;
    /** start() was called and onStartCommand hasn't picked it up yet (keeps the UI polling). */
    static volatile boolean pending;
    /** The last run stopped on a failure retrying won't fix (no space, release changed): don't auto-retry. */
    static volatile boolean fatal;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    static volatile String status = "";
    static volatile long done, total;
    /** Last failure (null while running or after success). */
    static volatile String error;

    private final boolean[] cancel = new boolean[1];
    private final Handler main = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock wake;
    private WifiManager.WifiLock wifi;
    private long lastNote;

    /** Starts the download unless it is already running or not needed. */
    static void start(Context c) {
        if (running || pending || ClipPack.info(c) == null || ClipPack.installed(c)) return;
        try {
            pending = true;
            status = "Starting the download…";
            done = 0;
            total = 0;
            c.startForegroundService(new Intent(c, ClipPackService.class));
            // if the system never delivers onStartCommand, don't leave setup "starting" forever
            MAIN.postDelayed(() -> {
                if (pending && !running) {
                    pending = false;
                    error = "the download service didn't start";
                    status = "The download didn't start. Tap Retry download.";
                }
            }, 10_000);
        } catch (RuntimeException e) {
            pending = false;
            error = CrashLog.caught(c, "start clip download", e);
            status = "Couldn't start the download: " + error;
        }
    }

    static void pause(Context c) {
        if (!running) return;
        c.startService(new Intent(c, ClipPackService.class).setAction(ACTION_PAUSE));
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACTION_PAUSE.equals(intent.getAction())) {
            cancel[0] = true;
            if (!running) stopSelf();
            return START_NOT_STICKY;
        }
        startForegroundNow("Getting her clips ready…", 0, 0);
        if (running) return START_NOT_STICKY;
        running = true;
        pending = false;
        fatal = false;
        error = null;
        cancel[0] = false;
        status = "Connecting to GitHub…";
        done = 0;
        total = 0;
        lock();
        new Thread(this::work, "lillith-clippack").start();
        return START_NOT_STICKY;
    }

    private void work() {
        String err = null;
        try {
            // her bundled clips first, so the pack lands next to them; a failure there is
            // reported but must not stop the pack download (Start retries the unpack)
            try {
                AssetInstaller.install(this, null);
            } catch (Throwable e) {
                CrashLog.caught(this, "unpack bundled clips before the clip download", e);
            }
            ClipPack.Progress pr = (what, d, t) -> {
                status = what;
                done = d;
                total = t;
                note(what, d, t);
            };
            for (int round = 1; ; round++) {
                try {
                    ClipPack.download(this, pr, cancel);
                    break;
                } catch (java.io.IOException e) {
                    if (cancel[0] || ClipPack.isFatal(e) || round >= ROUNDS) throw e;
                    long waitS = 30L * round;
                    Log.w(TAG, "round " + round + " failed (" + e.getMessage() + "); retrying in " + waitS + " s");
                    for (long s = waitS; s > 0 && !cancel[0]; s--) {
                        pr.onProgress(String.format(Locale.US,
                                "No connection. Trying again in %d s (keeps what's downloaded)…", s), 0, 0);
                        Thread.sleep(1000);
                    }
                    if (cancel[0]) throw e;
                }
            }
            status = "✓ All her clips are installed";
            Log.i(TAG, "clip pack installed");
        } catch (Throwable e) {
            if (!cancel[0] && ClipPack.isFatal(e)) fatal = true;
            err = cancel[0] ? "Paused. Tap Download to carry on where it stopped."
                    : CrashLog.caught(this, "clip pack download", e);
        }
        final String fe = err;
        main.post(() -> finish(fe));
    }

    private void finish(String err) {
        unlock();
        error = err;
        if (err != null) status = cancel[0] ? err : "Download stopped: " + err;
        running = false;
        stopForeground(STOP_FOREGROUND_REMOVE);
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (err != null && !cancel[0]) {
            nm.notify(NOTE_ID, base("Her clips didn't finish downloading", "Tap to retry: " + err)
                    .setOngoing(false).setAutoCancel(true).build());
        } else if (err == null) {
            startAvatar();
        }
        stopSelf();
    }

    /** The clips are in: (re)start her so the engine loads the full set. */
    private void startAvatar() {
        if (!Settings.canDrawOverlays(this)) return; // setup still needs the overlay permission
        try {
            Prefs.get(this).edit().putBoolean(Prefs.KEY_SETUP_DONE, true).apply();
            if (OverlayService.running) {
                startService(new Intent(this, OverlayService.class).setAction(OverlayService.ACTION_STOP));
                OverlayService.running = false;
                Context app = getApplicationContext();
                main.postDelayed(() -> {
                    try {
                        app.startForegroundService(new Intent(app, OverlayService.class));
                        OverlayService.running = true;
                    } catch (RuntimeException e) {
                        CrashLog.caught(app, "restart overlay after clips", e);
                    }
                }, 800);
            } else {
                startForegroundService(new Intent(this, OverlayService.class));
                OverlayService.running = true;
            }
        } catch (RuntimeException e) {
            CrashLog.caught(this, "start overlay after clips", e);
        }
    }

    private Notification.Builder base(String title, String text) {
        NotificationManager nm = getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel(CHANNEL, "Lillith clip download",
                NotificationManager.IMPORTANCE_LOW));
        int pif = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent setup = PendingIntent.getActivity(this, 7,
                new Intent(this, SetupActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), pif);
        return new Notification.Builder(this, CHANNEL)
                .setContentTitle(title)
                .setContentText(text)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentIntent(setup)
                .setOnlyAlertOnce(true);
    }

    private void startForegroundNow(String text, long d, long t) {
        PendingIntent pause = PendingIntent.getService(this, 8,
                new Intent(this, ClipPackService.class).setAction(ACTION_PAUSE),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b = base("Downloading Lillith's clips", text).setOngoing(true)
                .addAction(new Notification.Action.Builder(null, "Pause", pause).build());
        if (t > 0) b.setProgress(1000, (int) Math.min(1000, d * 1000 / t), false);
        else b.setProgress(0, 0, true);
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTE_ID, b.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        } else {
            startForeground(NOTE_ID, b.build());
        }
    }

    private void note(String what, long d, long t) {
        long now = System.currentTimeMillis();
        if (now - lastNote < 1000) return;
        lastNote = now;
        String text = t > 1000 ? String.format(Locale.US, "%s %d / %d MB", what, d / 1_000_000, t / 1_000_000) : what;
        main.post(() -> {
            if (running) startForegroundNow(text, d, t);
        });
    }

    private void lock() {
        try {
            PowerManager pm = getSystemService(PowerManager.class);
            wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lillith:clippack");
            wake.setReferenceCounted(false);
            wake.acquire(6 * 60 * 60 * 1000L);
            WifiManager wm = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
            if (wm != null) {
                wifi = wm.createWifiLock(Build.VERSION.SDK_INT >= 29
                        ? WifiManager.WIFI_MODE_FULL_HIGH_PERF : WifiManager.WIFI_MODE_FULL, "lillith:clippack");
                wifi.setReferenceCounted(false);
                wifi.acquire();
            }
        } catch (RuntimeException e) {
            CrashLog.caught(this, "clip download locks", e);
        }
    }

    private void unlock() {
        try {
            if (wake != null && wake.isHeld()) wake.release();
            if (wifi != null && wifi.isHeld()) wifi.release();
        } catch (RuntimeException ignored) {
        }
        wake = null;
        wifi = null;
    }

    /**
     * Android 15+ caps dataSync foreground services (6 h a day) and calls this
     * when the cap is hit: stop cleanly; the partial piece is kept for next time.
     * (No @Override: the two-argument form is API 35, newer than the build's android.jar.)
     */
    public void onTimeout(int startId, int fgsType) {
        cancel[0] = true;
        stopSelf();
    }

    @Override
    public void onDestroy() {
        cancel[0] = true;
        unlock();
        super.onDestroy();
    }
}
