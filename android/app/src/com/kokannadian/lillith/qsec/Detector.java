package com.kokannadian.lillith.qsec;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * Read-only Android detectors: root / system-invasion signs (absolute, no
 * baseline needed) and risky grants (device admin, accessibility, overlay,
 * install-unknown, dangerous permissions, new apps) compared with the
 * {@link Baseline}. Nothing here changes the device or uses the network.
 */
public final class Detector {
    private Detector() {}

    static final String[] SU_PATHS = {
        "/system/bin/su", "/system/xbin/su", "/sbin/su", "/su/bin/su", "/system/sbin/su",
        "/vendor/bin/su", "/data/local/su", "/data/local/xbin/su", "/data/local/bin/su",
        "/system/bin/.ext/su", "/system/usr/we-need-root/su", "/cache/su", "/dev/su",
        "/system/app/Superuser.apk", "/system/app/SuperSU.apk",
    };
    static final String[] MAGISK_PATHS = {
        "/sbin/.magisk", "/data/adb/magisk", "/data/adb/magisk.db", "/data/adb/modules",
        "/debug_ramdisk/.magisk", "/cache/.disable_magisk", "/dev/.magisk.unblock", "/data/adb/post-fs-data.d",
    };
    static final String[] KSU_PATHS = {"/data/adb/ksu", "/data/adb/ksud", "/data/adb/ap", "/data/adb/apd"};
    static final String[] ROOT_APPS = {
        "com.topjohnwu.magisk", "io.github.vvb2060.magisk", "io.github.huskydg.magisk",
        "me.weishu.kernelsu", "me.bmax.apatch", "eu.chainfire.supersu", "com.noshufou.android.su",
        "com.koushikdutta.superuser", "com.kingroot.kinguser", "com.kingo.root", "com.zhiqupk.root.global",
    };
    /** Permissions that make a new app worth a closer look. */
    static final Set<String> SENSITIVE = new LinkedHashSet<>(Arrays.asList(
        "android.permission.READ_SMS", "android.permission.RECEIVE_SMS", "android.permission.SEND_SMS",
        "android.permission.READ_CALL_LOG", "android.permission.RECORD_AUDIO", "android.permission.CAMERA",
        "android.permission.ACCESS_FINE_LOCATION", "android.permission.ACCESS_BACKGROUND_LOCATION",
        "android.permission.READ_CONTACTS", "android.permission.READ_PHONE_STATE",
        "android.permission.BODY_SENSORS", "android.permission.READ_MEDIA_IMAGES",
        "android.permission.READ_EXTERNAL_STORAGE"));

    // No `$`: these values are pasted unquoted into a root shell command, where `$Inner` would expand.
    private static final Pattern SAFE = Pattern.compile("[A-Za-z0-9._/]+");
    private static final Pattern SAFE_LIST = Pattern.compile("[A-Za-z0-9._/$:]*");

    /** Splits {@code enabled_accessibility_services} (colon-separated components). */
    public static List<String> splitServices(String v) {
        List<String> out = new ArrayList<>();
        if (v == null) return out;
        for (String s : v.split(":")) {
            s = s.trim();
            if (!s.isEmpty() && !s.equals("null")) out.add(s);
        }
        return out;
    }

    static String q(String s) {
        return "'" + s.replace("'", "'\\''") + "'";
    }

    /** Whether su / Magisk / KernelSU / APatch is present (root-tier fixes allowed). */
    public static boolean rooted(DeviceFacts f) {
        for (String p : SU_PATHS) if (f.exists(p)) return true;
        for (String p : MAGISK_PATHS) if (f.exists(p)) return true;
        for (String p : KSU_PATHS) if (f.exists(p)) return true;
        return false;
    }

    /** Every finding (baseline may be null on the very first scan). */
    public static List<Finding> scan(DeviceFacts f, Baseline base) {
        List<Finding> out = new ArrayList<>();
        boolean rooted = rooted(f);
        rootSigns(f, out);
        systemIntegrity(f, rooted, out);
        grants(f, base, rooted, out);
        Collections.sort(out, (a, b) -> b.severity.compareTo(a.severity));
        return out;
    }

    private static List<Fix> list(Fix... v) {
        List<Fix> l = new ArrayList<>();
        for (Fix x : v) if (x != null) l.add(x);
        return l;
    }

    private static boolean safe(String s) {
        return s != null && SAFE.matcher(s).matches();
    }

    private static Fix disableApp(boolean rooted, String pkg) {
        if (!rooted || !safe(pkg)) return null;
        return Fix.root("Disable app (root)", "pm disable-user --user 0 " + pkg,
                "pm enable --user 0 " + pkg, "app " + pkg + " was enabled");
    }

    static void rootSigns(DeviceFacts f, List<Finding> out) {
        for (String p : SU_PATHS) {
            if (f.exists(p)) {
                out.add(new Finding("su_binary", Severity.CRITICAL, p, "su binary found: " + p,
                        "A program that hands out full root (superuser) access exists at " + p
                                + ". Stock phones never have one. If you didn't root this phone yourself, "
                                + "assume it is compromised: back up your data and re-flash the official firmware.",
                        list(Fix.link("Security settings", Fix.SECURITY, null))));
            }
        }
        String mounts = f.read("/proc/mounts");
        if (mounts == null) mounts = "";
        boolean magisk = mounts.contains("magisk");
        for (String p : MAGISK_PATHS) magisk |= f.exists(p);
        if (magisk) {
            out.add(new Finding("magisk", Severity.HIGH, "magisk", "Magisk root traces",
                    "Files or mounts from Magisk (a root tool) are present. Magisk can hide itself and give apps root. "
                            + "If you didn't install it, the system has been tampered with.",
                    list(Fix.link("Security settings", Fix.SECURITY, null))));
        }
        for (String p : KSU_PATHS) {
            if (f.exists(p)) {
                out.add(new Finding("kernelsu", Severity.HIGH, p, "KernelSU / APatch traces: " + p,
                        "A kernel-level root tool (KernelSU or APatch) left files at " + p
                                + ". It patches the kernel itself. If you didn't install it, re-flash the official firmware.",
                        list(Fix.link("Security settings", Fix.SECURITY, null))));
            }
        }
        Set<String> installed = new LinkedHashSet<>();
        for (DeviceFacts.AppInfo a : f.apps()) installed.add(a.pkg);
        for (String pkg : ROOT_APPS) {
            if (installed.contains(pkg)) {
                out.add(new Finding("root_app", Severity.HIGH, pkg, "Root manager app installed: " + pkg,
                        "The app " + pkg + " manages root access for other apps. Uninstall it unless you use it on purpose.",
                        list(Fix.link("Uninstall", Fix.DELETE, Fix.pkg(pkg)),
                                Fix.link("App info", Fix.APP_DETAILS, Fix.pkg(pkg)))));
            }
        }
    }

    static void systemIntegrity(DeviceFacts f, boolean rooted, List<Finding> out) {
        if ("0".equals(f.prop("ro.secure"))) {
            out.add(new Finding("ro_secure", Severity.CRITICAL, "ro.secure", "Insecure system build (ro.secure=0)",
                    "This build lets the debugging shell run as root without asking. Only engineering builds do that; "
                            + "a phone you use every day should never have it. Re-flash official firmware.",
                    list(Fix.link("Developer options", Fix.DEVELOPER, null))));
        }
        if ("1".equals(f.prop("ro.debuggable"))) {
            out.add(new Finding("ro_debuggable", Severity.HIGH, "ro.debuggable", "Debuggable system build",
                    "ro.debuggable=1 means every app on the phone can be inspected and changed through debugging. "
                            + "Retail phones ship with 0; this usually means a custom or tampered system.",
                    list(Fix.link("Developer options", Fix.DEVELOPER, null))));
        }
        String tags = f.prop("ro.build.tags");
        if (tags.contains("test-keys")) {
            out.add(new Finding("test_keys", Severity.MEDIUM, "ro.build.tags", "System signed with test keys",
                    "The system is signed with public test keys instead of the maker's private keys, so anyone can sign "
                            + "updates for it. Normal on some custom ROMs; on a stock phone it means the system was replaced.",
                    list(Fix.link("Security settings", Fix.SECURITY, null))));
        }
        String vbs = f.prop("ro.boot.verifiedbootstate");
        boolean unlocked = "orange".equals(vbs) || "0".equals(f.prop("ro.boot.flash.locked"))
                || "unlocked".equals(f.prop("ro.boot.vbmeta.device_state"));
        if (unlocked) {
            out.add(new Finding("bootloader", Severity.HIGH, "bootloader", "Bootloader is unlocked",
                    "An unlocked bootloader lets anyone with the phone in hand flash a modified system, and Android can't "
                            + "verify that the system wasn't changed. Relock it (this wipes the phone) unless you need it unlocked.",
                    list(Fix.link("Developer options", Fix.DEVELOPER, null))));
        } else if ("red".equals(vbs) || "yellow".equals(vbs)) {
            out.add(new Finding("verified_boot", "red".equals(vbs) ? Severity.CRITICAL : Severity.MEDIUM, "verifiedbootstate",
                    "Verified boot state: " + vbs,
                    "red".equals(vbs)
                            ? "Verified boot found that the system is corrupted or modified. Re-flash official firmware."
                            : "The phone boots a system signed with a custom key. Fine if you installed a custom ROM yourself.",
                    list(Fix.link("Security settings", Fix.SECURITY, null))));
        }
        String verity = f.prop("ro.boot.veritymode");
        if ("disabled".equals(verity) || "logging".equals(verity)) {
            out.add(new Finding("verity", Severity.HIGH, "veritymode", "dm-verity is " + verity,
                    "dm-verity checks every block of the system partition; with it off, changes to the system go unnoticed.",
                    list(Fix.link("Security settings", Fix.SECURITY, null))));
        }
        String mounts = f.read("/proc/mounts");
        if (mounts != null) {
            for (String line : mounts.split("\n")) {
                String[] w = line.trim().split("\\s+");
                if (w.length < 4) continue;
                boolean sys = w[1].equals("/system") || w[1].equals("/vendor") || w[1].equals("/product")
                        || (w[1].equals("/") && !w[2].equals("rootfs") && !w[2].equals("tmpfs"));
                if (sys && (w[3].startsWith("rw,") || w[3].equals("rw"))) {
                    out.add(new Finding("system_rw", Severity.HIGH, w[1], w[1] + " is mounted writable",
                            "The system partition " + w[1] + " is mounted read-write. On a normal phone it is always "
                                    + "read-only; writable means something with root remounted it to change system files.",
                            list(Fix.link("Security settings", Fix.SECURITY, null))));
                }
            }
        }
        String se = f.selinux();
        if ("Permissive".equalsIgnoreCase(se) || "Disabled".equalsIgnoreCase(se)) {
            out.add(new Finding("selinux", Severity.CRITICAL, "selinux", "SELinux is " + se,
                    "SELinux is Android's main wall between apps and the system. With it " + se.toLowerCase()
                            + ", one bad app can reach everything. Stock phones are always Enforcing.",
                    list(rooted ? Fix.root("Set Enforcing (root)", "setenforce 1", "setenforce 0", "SELinux was " + se) : null,
                            Fix.link("Security settings", Fix.SECURITY, null))));
        }
        if ("1".equals(f.global("adb_enabled"))) {
            out.add(new Finding("adb", Severity.MEDIUM, "adb_enabled", "USB debugging is on",
                    "USB debugging lets a computer you once allowed install apps and read data. Turn it off when you aren't developing.",
                    list(Fix.link("Developer options", Fix.DEVELOPER, null),
                            rooted ? Fix.root("Turn off USB debugging (root)", "settings put global adb_enabled 0",
                                    "settings put global adb_enabled 1", "adb_enabled was 1") : null)));
        }
    }

    static void grants(DeviceFacts f, Baseline base, boolean rooted, List<Finding> out) {
        String self = f.selfPackage();
        for (String admin : f.deviceAdmins()) {
            String pkg = admin.contains("/") ? admin.substring(0, admin.indexOf('/')) : admin;
            boolean isNew = base != null && !base.admins.contains(admin);
            out.add(new Finding("device_admin", isNew ? Severity.HIGH : Severity.MEDIUM, admin,
                    (isNew ? "New device admin: " : "Device admin: ") + pkg,
                    pkg + " is a device administrator: it can lock or wipe the phone and blocks its own uninstall. "
                            + (isNew ? "It became one after the baseline. " : "")
                            + "Banking malware and stalkerware do this. Turn it off (Device admin apps), then uninstall it if you don't know it.",
                    list(Fix.link("Device admin apps", Fix.DEVICE_ADMINS, null),
                            Fix.link("App info", Fix.APP_DETAILS, Fix.pkg(pkg)),
                            Fix.link("Uninstall", Fix.DELETE, Fix.pkg(pkg)),
                            rooted && safe(admin) ? Fix.root("Remove admin (root)", "dpm remove-active-admin --user 0 " + admin,
                                    null, "admin " + admin + " was active (re-activate from the app itself)") : null,
                            disableApp(rooted, pkg))));
        }
        String acc = f.enabledAccessibility();
        List<String> services = splitServices(acc);
        for (String svc : services) {
            String pkg = svc.contains("/") ? svc.substring(0, svc.indexOf('/')) : svc;
            if (pkg.equals(self)) continue;
            boolean isNew = base != null && !base.accessibility.contains(svc);
            List<String> rest = new ArrayList<>(services);
            rest.remove(svc);
            String restValue = Baseline.join(rest);
            restValue = restValue.replace(',', ':');
            out.add(new Finding("accessibility", isNew ? Severity.HIGH : Severity.MEDIUM, svc,
                    (isNew ? "New accessibility service: " : "Accessibility service on: ") + pkg,
                    pkg + " can read everything on screen and tap for you, including passwords and one-time codes. "
                            + (isNew ? "It was turned on after the baseline. " : "")
                            + "This is the most common way Android malware takes over. Turn it off unless it's a tool you rely on.",
                    list(Fix.link("Accessibility settings", Fix.ACCESSIBILITY, null),
                            Fix.link("Uninstall", Fix.DELETE, Fix.pkg(pkg)),
                            rooted && !svc.isEmpty() && SAFE_LIST.matcher(acc).matches() ? Fix.root("Turn off (root)",
                                    "settings put secure enabled_accessibility_services " + q(restValue),
                                    "settings put secure enabled_accessibility_services {value}",
                                    "enabled_accessibility_services (live value at Run)") : null)));
        }
        long baselineTime = base == null ? Long.MAX_VALUE : base.created;
        for (DeviceFacts.AppInfo a : f.apps()) {
            if (a.pkg.equals(self)) continue;
            boolean newApp = base != null && !base.apps.contains(a.pkg) && a.firstInstall >= baselineTime;
            if (a.overlay && !a.system) {
                boolean isNew = base != null && !base.overlay.contains(a.pkg);
                out.add(new Finding("overlay", isNew ? Severity.MEDIUM : Severity.LOW, a.pkg,
                        "Can draw over other apps: " + a.label,
                        a.label + " (" + a.pkg + ") may draw over other apps. Malware uses this to put fake login screens "
                                + "on top of real apps. " + (isNew ? "It got this after the baseline. " : "")
                                + "Revoke it unless the app needs it (chat heads, screen filters).",
                        list(Fix.link("Revoke overlay", Fix.OVERLAY, Fix.pkg(a.pkg)),
                                rooted && safe(a.pkg) ? Fix.root("Revoke overlay (root)",
                                        "appops set " + a.pkg + " SYSTEM_ALERT_WINDOW ignore",
                                        "appops set " + a.pkg + " SYSTEM_ALERT_WINDOW {value}",
                                        "SYSTEM_ALERT_WINDOW (live mode at Run)") : null)));
            }
            if (a.installUnknown && !a.system) {
                boolean isNew = base != null && !base.installUnknown.contains(a.pkg);
                out.add(new Finding("install_unknown", isNew ? Severity.HIGH : Severity.MEDIUM, a.pkg,
                        "Can install other apps: " + a.label,
                        a.label + " (" + a.pkg + ") is allowed to install apps from outside the Play Store. "
                                + "Droppers use this to pull in more malware. " + (isNew ? "It got this after the baseline. " : "")
                                + "Revoke it unless you install apps through it on purpose.",
                        list(Fix.link("Revoke install permission", Fix.UNKNOWN_SOURCES, Fix.pkg(a.pkg)),
                                rooted && safe(a.pkg) ? Fix.root("Revoke install permission (root)",
                                        "appops set " + a.pkg + " REQUEST_INSTALL_PACKAGES ignore",
                                        "appops set " + a.pkg + " REQUEST_INSTALL_PACKAGES {value}",
                                        "REQUEST_INSTALL_PACKAGES (live mode at Run)") : null)));
            }
            if (a.system) continue;
            List<String> sensitive = new ArrayList<>();
            List<String> before = base == null ? Collections.<String>emptyList() : base.permsOf(a.pkg);
            for (String p : a.dangerousGranted) {
                if (SENSITIVE.contains(p) && (newApp || (base != null && base.apps.contains(a.pkg) && !before.contains(p)))) {
                    sensitive.add(p.replace("android.permission.", ""));
                }
            }
            if (newApp) {
                out.add(new Finding("new_app", sensitive.isEmpty() ? Severity.LOW : Severity.MEDIUM, a.pkg,
                        "New app since the baseline: " + a.label,
                        a.label + " (" + a.pkg + ") was installed after the baseline"
                                + (sensitive.isEmpty() ? "." : " and already holds: " + Baseline.join(sensitive) + ".")
                                + " If you don't recognise it, uninstall it.",
                        list(Fix.link("App info", Fix.APP_DETAILS, Fix.pkg(a.pkg)),
                                Fix.link("Uninstall", Fix.DELETE, Fix.pkg(a.pkg)), disableApp(rooted, a.pkg))));
            } else if (!sensitive.isEmpty()) {
                out.add(new Finding("new_permission", Severity.MEDIUM, a.pkg,
                        a.label + " gained sensitive permissions",
                        a.label + " (" + a.pkg + ") was granted " + Baseline.join(sensitive)
                                + " after the baseline. Check that you allowed this on purpose.",
                        list(Fix.link("App permissions", Fix.APP_DETAILS, Fix.pkg(a.pkg)), disableApp(rooted, a.pkg))));
            }
        }
    }
}
