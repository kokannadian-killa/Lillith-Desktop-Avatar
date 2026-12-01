package com.kokannadian.lillith;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.AlertDialog;
import android.app.ApplicationExitInfo;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.util.Log;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * Crash log Ko can send us: {@code getExternalFilesDir(null)/crash.log}
 * (Android/data/com.kokannadian.lillith/files/crash.log over USB, no root).
 * Holds Java uncaught exceptions, Rust panics (liblillith_android writes the
 * same file through its panic hook) and, on Android 11+, the system's own
 * reason for each earlier exit of the app (native crash, ANR, low-memory
 * kill...), which is what an "it just closed" leaves behind. Setup offers
 * "Share crash log" (plain-text share; nothing is sent anywhere by the app).
 */
final class CrashLog {
    private static final String TAG = "LillithCrash";
    private static final String NAME = "crash.log";
    private static final long MAX_BYTES = 512 * 1024;
    private static final String KEY_EXIT_SEEN = "exit_info_seen_ts";
    private static final String KEY_LOG_SEEN = "crash_log_seen_len";

    private CrashLog() {}

    /** The log file (external app dir when mounted, else internal files). */
    static File file(Context c) {
        File dir = null;
        try {
            dir = c.getExternalFilesDir(null);
        } catch (RuntimeException ignored) {
        }
        if (dir == null) dir = c.getFilesDir();
        //noinspection ResultOfMethodCallIgnored
        dir.mkdirs();
        return new File(dir, NAME);
    }

    /** Installs the Java handler (chained to the system one) and records past exits. */
    static void install(Context ctx) {
        final Context app = ctx.getApplicationContext() != null ? ctx.getApplicationContext() : ctx;
        final Thread.UncaughtExceptionHandler prev = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            try {
                append(app, "UNCAUGHT EXCEPTION in thread \"" + t.getName() + "\"\n" + stack(e));
            } catch (Throwable ignored) {
            }
            if (prev != null) prev.uncaughtException(t, e);
        });
        try {
            NativeEngine.installCrashLog(file(app).getAbsolutePath());
        } catch (Throwable e) {
            Log.w(TAG, "native panic hook not installed", e);
        }
        try {
            recordExitReasons(app);
        } catch (Throwable e) {
            Log.w(TAG, "exit reasons unavailable", e);
        }
    }

    /** Appends a timestamped entry (best effort, never throws). */
    static synchronized void append(Context c, String entry) {
        try {
            File f = file(c);
            if (f.length() > MAX_BYTES) {
                File old = new File(f.getParentFile(), NAME + ".1");
                //noinspection ResultOfMethodCallIgnored
                old.delete();
                //noinspection ResultOfMethodCallIgnored
                f.renameTo(old);
            }
            String head = "=== " + now() + " | Lillith " + version(c) + " | " + Build.MANUFACTURER + " "
                    + Build.MODEL + " | Android " + Build.VERSION.RELEASE + " (API " + Build.VERSION.SDK_INT
                    + ") ===\n";
            try (FileOutputStream os = new FileOutputStream(f, true)) {
                os.write((head + entry + "\n\n").getBytes(StandardCharsets.UTF_8));
            }
            Log.e(TAG, entry);
        } catch (Throwable ignored) {
        }
    }

    /** Logs a caught failure and returns a one-line message for the UI. */
    static String caught(Context c, String where, Throwable e) {
        append(c, "CAUGHT in " + where + "\n" + stack(e));
        String m = e.getMessage();
        return e.getClass().getSimpleName() + (m != null && !m.isEmpty() ? ": " + m : "");
    }

    /** Shows {@code msg} in a dialog with a "Share crash log" button (UI thread). */
    static void showError(Activity a, String title, String msg) {
        try {
            if (a.isFinishing() || (Build.VERSION.SDK_INT >= 17 && a.isDestroyed())) return;
            new AlertDialog.Builder(a)
                    .setTitle(title)
                    .setMessage(msg + "\n\nDetails were saved to " + file(a).getAbsolutePath())
                    .setPositiveButton("OK", null)
                    .setNeutralButton("Share crash log", (d, w) -> share(a))
                    .show();
        } catch (Throwable ignored) {
        }
    }

    /** True when the log has entries Ko hasn't been told about yet. */
    static boolean hasNew(Context c) {
        long len = file(c).length();
        return len > 0 && len != Prefs.get(c).getLong(KEY_LOG_SEEN, 0);
    }

    static void markSeen(Context c) {
        Prefs.get(c).edit().putLong(KEY_LOG_SEEN, file(c).length()).apply();
    }

    static boolean exists(Context c) {
        return file(c).length() > 0;
    }

    /** Plain-text share of the newest part of the log (no FileProvider needed). */
    static void share(Activity a) {
        try {
            String text = tail(file(a), 120 * 1024);
            if (text.isEmpty()) text = "(the crash log is empty)";
            Intent send = new Intent(Intent.ACTION_SEND)
                    .setType("text/plain")
                    .putExtra(Intent.EXTRA_SUBJECT, "Lillith crash log")
                    .putExtra(Intent.EXTRA_TEXT, text);
            a.startActivity(Intent.createChooser(send, "Share Lillith crash log"));
            markSeen(a);
        } catch (Throwable e) {
            append(a, "share failed\n" + stack(e));
        }
    }

    static String stack(Throwable e) {
        StringWriter sw = new StringWriter();
        e.printStackTrace(new PrintWriter(sw));
        return sw.toString();
    }

    private static void recordExitReasons(Context c) {
        if (Build.VERSION.SDK_INT < 30) return;
        ActivityManager am = (ActivityManager) c.getSystemService(Context.ACTIVITY_SERVICE);
        if (am == null) return;
        List<ApplicationExitInfo> list = am.getHistoricalProcessExitReasons(c.getPackageName(), 0, 10);
        long seen = Prefs.get(c).getLong(KEY_EXIT_SEEN, 0);
        long newest = seen;
        StringBuilder sb = new StringBuilder();
        for (ApplicationExitInfo x : list) {
            if (x.getTimestamp() <= seen) continue;
            newest = Math.max(newest, x.getTimestamp());
            int r = x.getReason();
            // a normal exit or the user swiping her away isn't a crash
            if (r == ApplicationExitInfo.REASON_EXIT_SELF || r == ApplicationExitInfo.REASON_USER_REQUESTED
                    || r == ApplicationExitInfo.REASON_USER_STOPPED) continue;
            sb.append("previous exit at ").append(fmt(x.getTimestamp())).append(": ")
                    .append(reason(r)).append(" (status ").append(x.getStatus())
                    .append(", importance ").append(x.getImportance())
                    .append(", pss ").append(x.getPss() / 1024).append(" MB, rss ")
                    .append(x.getRss() / 1024).append(" MB) ")
                    .append(x.getDescription() == null ? "" : x.getDescription()).append('\n');
            if (r == ApplicationExitInfo.REASON_ANR || r == ApplicationExitInfo.REASON_CRASH_NATIVE) {
                try (InputStream in = x.getTraceInputStream()) {
                    if (in != null) sb.append(readCapped(in, 48 * 1024)).append('\n');
                } catch (Throwable ignored) {
                }
            }
        }
        if (newest != seen) Prefs.get(c).edit().putLong(KEY_EXIT_SEEN, newest).apply();
        if (sb.length() > 0) append(c, "SYSTEM EXIT REASONS\n" + sb);
    }

    private static String reason(int r) {
        switch (r) {
            case ApplicationExitInfo.REASON_ANR: return "ANR (app not responding)";
            case ApplicationExitInfo.REASON_CRASH: return "Java crash";
            case ApplicationExitInfo.REASON_CRASH_NATIVE: return "native crash";
            case ApplicationExitInfo.REASON_LOW_MEMORY: return "killed for low memory";
            case ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE: return "excessive resource usage";
            case ApplicationExitInfo.REASON_INITIALIZATION_FAILURE: return "initialization failure";
            case ApplicationExitInfo.REASON_PERMISSION_CHANGE: return "permission change";
            case ApplicationExitInfo.REASON_SIGNALED: return "signaled";
            case ApplicationExitInfo.REASON_DEPENDENCY_DIED: return "dependency died";
            case ApplicationExitInfo.REASON_OTHER: return "other (system)";
            default: return "reason " + r;
        }
    }

    private static String readCapped(InputStream in, int cap) throws java.io.IOException {
        ByteArrayOutputStream bo = new ByteArrayOutputStream();
        byte[] buf = new byte[8192];
        int n;
        while ((n = in.read(buf)) > 0 && bo.size() < cap) bo.write(buf, 0, Math.min(n, cap - bo.size()));
        return new String(bo.toByteArray(), StandardCharsets.UTF_8);
    }

    private static String tail(File f, int max) {
        if (!f.isFile()) return "";
        try (FileInputStream in = new FileInputStream(f)) {
            long skip = Math.max(0, f.length() - max);
            long s = 0;
            while (s < skip) {
                long k = in.skip(skip - s);
                if (k <= 0) break;
                s += k;
            }
            return readCapped(in, max);
        } catch (Throwable e) {
            return "";
        }
    }

    private static String version(Context c) {
        try {
            return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).versionName;
        } catch (Throwable e) {
            return "?";
        }
    }

    private static String now() {
        return fmt(System.currentTimeMillis());
    }

    private static String fmt(long ms) {
        return new SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS Z", Locale.US).format(new Date(ms));
    }
}
