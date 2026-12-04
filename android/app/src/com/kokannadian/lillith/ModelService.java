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
import android.util.Log;

import java.io.File;
import java.util.Locale;

/**
 * Downloads one chat model ({@link ModelDownload}) as a foreground dataSync
 * service, only after the user tapped Download in {@link ModelActivity}. Same
 * shape as {@link ClipPackService}: wake + Wi-Fi locks while it runs, Range
 * resume, retry rounds with backoff, a Pause action, and progress in static
 * fields the UI polls. When the file is in and its SHA-256 checks out it
 * becomes the chat model (Prefs), so chat loads it from then on, across
 * restarts. Nothing here ever sees chat text.
 */
public final class ModelService extends Service {
    private static final String TAG = "lillith_model";
    static final String ACTION_PAUSE = "com.kokannadian.lillith.MODEL_PAUSE";
    static final String EXTRA_MODEL = "model_id";
    private static final String CHANNEL = "lillith_model";
    private static final int NOTE_ID = 9;
    private static final int ROUNDS = 6;

    static volatile boolean running, pending, fatal;
    static volatile String modelId;
    static volatile String status = "";
    static volatile long done, total;
    static volatile String error;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private final boolean[] cancel = new boolean[1];
    private final Handler main = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock wake;
    private WifiManager.WifiLock wifi;
    private long lastNote;
    private ModelDownload.Model model;

    static void start(Context c, ModelDownload.Model m) {
        if (running || pending) return;
        try {
            pending = true;
            modelId = m.id;
            fatal = false;
            error = null;
            status = "Starting the download…";
            done = ModelDownload.have(ModelDownload.dir(c), m);
            total = m.size;
            c.startForegroundService(new Intent(c, ModelService.class).putExtra(EXTRA_MODEL, m.id));
            MAIN.postDelayed(() -> {
                if (pending && !running) {
                    pending = false;
                    error = "the download service didn't start";
                    status = "The download didn't start. Tap Download again.";
                }
            }, 10_000);
        } catch (RuntimeException e) {
            pending = false;
            error = CrashLog.caught(c, "start model download", e);
            status = "Couldn't start the download: " + error;
        }
    }

    static void pause(Context c) {
        if (!running) return;
        c.startService(new Intent(c, ModelService.class).setAction(ACTION_PAUSE));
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
        startForegroundNow("Getting the chat model…", 0, 0);
        if (running) return START_NOT_STICKY;
        ModelDownload.Model m = intent == null ? null : ModelDownload.byId(intent.getStringExtra(EXTRA_MODEL));
        if (m == null) {
            pending = false;
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
            return START_NOT_STICKY;
        }
        model = m;
        modelId = m.id;
        running = true;
        pending = false;
        fatal = false;
        error = null;
        cancel[0] = false;
        status = "Connecting to Hugging Face…";
        lock();
        new Thread(this::work, "lillith-model-dl").start();
        return START_NOT_STICKY;
    }

    private void work() {
        String err = null;
        File out = null;
        try {
            ClipPack.Progress pr = (what, d, t) -> {
                status = what;
                if (t > 1) {
                    done = d;
                    total = t;
                }
                note(what, d, t);
            };
            File dir = ModelDownload.dir(this);
            for (int round = 1; ; round++) {
                try {
                    //noinspection ResultOfMethodCallIgnored
                    dir.mkdirs();
                    out = ModelDownload.download(dir, model, dir.getUsableSpace(), pr, cancel);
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
            Prefs.get(this).edit()
                    .putString(Prefs.KEY_MODEL, out.getAbsolutePath())
                    .remove(Prefs.KEY_MODEL_LOADING)
                    .apply();
            status = "✓ " + model.name + " is ready. Chat uses it now.";
            done = total = model.size;
        } catch (Throwable e) {
            if (!cancel[0] && ClipPack.isFatal(e)) fatal = true;
            err = cancel[0] ? "Paused. Tap Download to carry on where it stopped."
                    : CrashLog.caught(this, "model download", e);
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
            nm.notify(NOTE_ID, base("The chat model didn't finish downloading", "Tap to retry: " + err)
                    .setOngoing(false).setAutoCancel(true).build());
        } else if (err == null) {
            nm.notify(NOTE_ID, base("Chat model ready", model.name + " is downloaded and checked.")
                    .setOngoing(false).setAutoCancel(true).build());
        }
        stopSelf();
    }

    private Notification.Builder base(String title, String text) {
        NotificationManager nm = getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel(CHANNEL, "Lillith chat model download",
                NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(this, 9,
                new Intent(this, ModelActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Builder(this, CHANNEL)
                .setContentTitle(title)
                .setContentText(text)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentIntent(open)
                .setOnlyAlertOnce(true);
    }

    private void startForegroundNow(String text, long d, long t) {
        PendingIntent pause = PendingIntent.getService(this, 10,
                new Intent(this, ModelService.class).setAction(ACTION_PAUSE),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b = base("Downloading the chat model", text).setOngoing(true)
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
            wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lillith:model");
            wake.setReferenceCounted(false);
            wake.acquire(6 * 60 * 60 * 1000L);
            WifiManager wm = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
            if (wm != null) {
                wifi = wm.createWifiLock(Build.VERSION.SDK_INT >= 29
                        ? WifiManager.WIFI_MODE_FULL_HIGH_PERF : WifiManager.WIFI_MODE_FULL, "lillith:model");
                wifi.setReferenceCounted(false);
                wifi.acquire();
            }
        } catch (RuntimeException e) {
            CrashLog.caught(this, "model download locks", e);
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

    /** Android 15+ dataSync cap reached: stop cleanly; the .part is kept. (API 35 signature, no @Override.) */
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
