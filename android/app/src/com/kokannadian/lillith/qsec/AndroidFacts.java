package com.kokannadian.lillith.qsec;

import android.app.AppOpsManager;
import android.app.admin.DevicePolicyManager;
import android.content.ComponentName;
import android.content.ContentResolver;
import android.content.Context;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.PermissionInfo;
import android.os.Build;
import android.provider.Settings;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.TimeUnit;

/**
 * The real {@link DeviceFacts}: public Android APIs plus read-only
 * {@code getprop} / {@code getenforce}. No root, no network. Paths an app
 * isn't allowed to see (e.g. /data/adb) simply read as absent.
 */
public final class AndroidFacts implements DeviceFacts {
    private final Context ctx;
    private final Map<String, String> props = new HashMap<>();
    private final Map<String, Boolean> dangerous = new HashMap<>();
    private List<AppInfo> apps;

    public AndroidFacts(Context ctx) {
        this.ctx = ctx.getApplicationContext();
    }

    @Override
    public boolean exists(String path) {
        try {
            return new File(path).exists();
        } catch (SecurityException e) {
            return false;
        }
    }

    /** Output of a short read-only command; "" on any failure or after 5 s (a hung tool can't hang the scan). */
    private static String exec(String... argv) {
        try {
            final Process p = new ProcessBuilder(argv).start(); // stdout only; stderr drained below
            try {
                p.getOutputStream().close();
            } catch (IOException ignored) {
                // already closed
            }
            final StringBuffer sb = new StringBuffer();
            Thread t = new Thread(() -> {
                try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
                    String l;
                    while ((l = r.readLine()) != null) {
                        if (sb.length() < 4096) sb.append(l).append('\n');
                    }
                } catch (IOException ignored) {
                    // process died
                }
            }, "qsec-exec-out");
            t.setDaemon(true);
            t.start();
            Thread e = new Thread(() -> {
                try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getErrorStream(), StandardCharsets.UTF_8))) {
                    while (r.readLine() != null) {
                        // drain stderr so a warning cannot fill the pipe or enter the reading
                    }
                } catch (IOException ignored) {
                    // process died
                }
            }, "qsec-exec-err");
            e.setDaemon(true);
            e.start();
            if (!p.waitFor(5, TimeUnit.SECONDS)) {
                p.destroyForcibly();
                return "";
            }
            t.join(1000);
            e.join(500);
            return sb.toString().trim();
        } catch (IOException | InterruptedException | SecurityException e) {
            return "";
        }
    }

    @Override
    public String prop(String key) {
        String v = props.get(key);
        if (v == null) {
            v = exec("getprop", key);
            props.put(key, v);
        }
        return v;
    }

    @Override
    public String read(String path) {
        try (InputStream in = new FileInputStream(path)) {
            byte[] buf = new byte[256 * 1024];
            int n = 0;
            int r;
            while (n < buf.length && (r = in.read(buf, n, buf.length - n)) > 0) n += r;
            return new String(buf, 0, n, StandardCharsets.UTF_8);
        } catch (IOException | SecurityException e) {
            return null;
        }
    }

    @Override
    public String selinux() {
        String e = read("/sys/fs/selinux/enforce");
        if (e != null) return e.trim().equals("1") ? "Enforcing" : "Permissive";
        String g = exec("getenforce");
        return g.startsWith("Enforcing") || g.startsWith("Permissive") || g.startsWith("Disabled") ? g.split("\\s")[0] : "";
    }

    @Override
    public String global(String key) {
        String v = Settings.Global.getString(ctx.getContentResolver(), key);
        return v == null ? "" : v;
    }

    @Override
    public List<String> deviceAdmins() {
        List<String> out = new ArrayList<>();
        DevicePolicyManager dpm = (DevicePolicyManager) ctx.getSystemService(Context.DEVICE_POLICY_SERVICE);
        List<ComponentName> l = dpm == null ? null : dpm.getActiveAdmins();
        if (l != null) for (ComponentName c : l) out.add(c.flattenToString());
        return out;
    }

    @Override
    public String enabledAccessibility() {
        ContentResolver cr = ctx.getContentResolver();
        String v = Settings.Secure.getString(cr, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
        return v == null ? "" : v;
    }

    @Override
    public String selfPackage() {
        return ctx.getPackageName();
    }

    private boolean isDangerous(PackageManager pm, String perm) {
        Boolean d = dangerous.get(perm);
        if (d == null) {
            try {
                PermissionInfo pi = pm.getPermissionInfo(perm, 0);
                int base = Build.VERSION.SDK_INT >= 28 ? pi.getProtection() : (pi.protectionLevel & PermissionInfo.PROTECTION_MASK_BASE);
                d = base == PermissionInfo.PROTECTION_DANGEROUS;
            } catch (PackageManager.NameNotFoundException e) {
                d = false;
            }
            dangerous.put(perm, d);
        }
        return d;
    }

    @SuppressWarnings("deprecation")
    private static int op(AppOpsManager ops, String op, int uid, String pkg) {
        try {
            return Build.VERSION.SDK_INT >= 29 ? ops.unsafeCheckOpNoThrow(op, uid, pkg) : ops.checkOpNoThrow(op, uid, pkg);
        } catch (RuntimeException e) {
            return AppOpsManager.MODE_DEFAULT;
        }
    }

    @Override
    public List<AppInfo> apps() {
        if (apps != null) return apps;
        PackageManager pm = ctx.getPackageManager();
        AppOpsManager ops = (AppOpsManager) ctx.getSystemService(Context.APP_OPS_SERVICE);
        List<AppInfo> out = new ArrayList<>();
        @SuppressWarnings("deprecation")
        List<PackageInfo> pkgs = pm.getInstalledPackages(PackageManager.GET_PERMISSIONS);
        for (PackageInfo p : pkgs) {
            ApplicationInfo ai = p.applicationInfo;
            if (ai == null) continue;
            boolean system = (ai.flags & (ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_UPDATED_SYSTEM_APP)) != 0;
            List<String> granted = new ArrayList<>();
            boolean wantsOverlay = false;
            boolean wantsInstall = false;
            if (p.requestedPermissions != null) {
                for (int i = 0; i < p.requestedPermissions.length; i++) {
                    String perm = p.requestedPermissions[i];
                    if ("android.permission.SYSTEM_ALERT_WINDOW".equals(perm)) wantsOverlay = true;
                    if ("android.permission.REQUEST_INSTALL_PACKAGES".equals(perm)) wantsInstall = true;
                    boolean g = p.requestedPermissionsFlags != null
                            && (p.requestedPermissionsFlags[i] & PackageInfo.REQUESTED_PERMISSION_GRANTED) != 0;
                    if (g && isDangerous(pm, perm)) granted.add(perm);
                }
            }
            boolean overlay = wantsOverlay && ops != null
                    && op(ops, AppOpsManager.OPSTR_SYSTEM_ALERT_WINDOW, ai.uid, p.packageName) == AppOpsManager.MODE_ALLOWED;
            boolean install = wantsInstall && ops != null
                    && op(ops, "android:request_install_packages", ai.uid, p.packageName) == AppOpsManager.MODE_ALLOWED;
            CharSequence label = pm.getApplicationLabel(ai);
            out.add(new AppInfo(p.packageName, label == null ? p.packageName : label.toString(), system,
                    p.firstInstallTime, granted, overlay, install));
        }
        apps = out;
        return out;
    }
}
