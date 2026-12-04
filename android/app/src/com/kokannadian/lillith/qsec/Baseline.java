package com.kokannadian.lillith.qsec;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Properties;
import java.util.TreeSet;

/**
 * What "normal" looked like on the first scan. Kept only on the phone
 * ({@code files/.biotek/quantumsec/host-defense/baseline.properties}).
 */
public final class Baseline {
    public final long created;
    public final TreeSet<String> apps = new TreeSet<>();
    public final TreeSet<String> admins = new TreeSet<>();
    public final TreeSet<String> accessibility = new TreeSet<>();
    public final TreeSet<String> overlay = new TreeSet<>();
    public final TreeSet<String> installUnknown = new TreeSet<>();
    public final Properties perms = new Properties();

    private Baseline(long created) {
        this.created = created;
    }

    /** Snapshot of the device now. */
    public static Baseline capture(DeviceFacts f, long now) {
        Baseline b = new Baseline(now);
        for (DeviceFacts.AppInfo a : f.apps()) {
            b.apps.add(a.pkg);
            if (a.overlay) b.overlay.add(a.pkg);
            if (a.installUnknown) b.installUnknown.add(a.pkg);
            b.perms.setProperty(a.pkg, join(new TreeSet<>(a.dangerousGranted)));
        }
        b.admins.addAll(f.deviceAdmins());
        b.accessibility.addAll(Detector.splitServices(f.enabledAccessibility()));
        return b;
    }

    /** Dangerous permissions an app had at the baseline. */
    public List<String> permsOf(String pkg) {
        String v = perms.getProperty(pkg);
        if (v == null || v.isEmpty()) return Collections.emptyList();
        return Arrays.asList(v.split(","));
    }

    public void save(File file) throws IOException {
        File dir = file.getParentFile();
        if (dir != null && !dir.isDirectory() && !dir.mkdirs()) throw new IOException("mkdir " + dir);
        Properties p = new Properties();
        p.setProperty("created", Long.toString(created));
        p.setProperty("apps", join(apps));
        p.setProperty("admins", join(admins));
        p.setProperty("accessibility", join(accessibility));
        p.setProperty("overlay", join(overlay));
        p.setProperty("installUnknown", join(installUnknown));
        for (String k : perms.stringPropertyNames()) p.setProperty("perm." + k, perms.getProperty(k));
        File tmp = new File(file.getPath() + ".tmp"); // write whole, then rename: no torn baseline
        try (OutputStream o = new FileOutputStream(tmp)) {
            p.store(o, "QuantumSec Android baseline (local only)");
        }
        if (!tmp.renameTo(file) && !(file.delete() && tmp.renameTo(file))) throw new IOException("can't replace " + file);
    }

    /** Saved baseline, or null. */
    public static Baseline load(File file) {
        if (!file.isFile()) return null;
        Properties p = new Properties();
        try (InputStream in = new FileInputStream(file)) {
            p.load(in);
        } catch (IOException | IllegalArgumentException e) {
            return null; // unreadable or malformed (e.g. a malformed unicode escape from a torn write): start over
        }
        long created;
        try {
            created = Long.parseLong(p.getProperty("created", "0"));
        } catch (NumberFormatException e) {
            created = 0;
        }
        Baseline b = new Baseline(created);
        split(p.getProperty("apps"), b.apps);
        split(p.getProperty("admins"), b.admins);
        split(p.getProperty("accessibility"), b.accessibility);
        split(p.getProperty("overlay"), b.overlay);
        split(p.getProperty("installUnknown"), b.installUnknown);
        for (String k : p.stringPropertyNames()) {
            if (k.startsWith("perm.")) b.perms.setProperty(k.substring(5), p.getProperty(k));
        }
        return b;
    }

    static String join(Iterable<String> v) {
        StringBuilder sb = new StringBuilder();
        for (String s : v) {
            if (sb.length() > 0) sb.append(',');
            sb.append(s);
        }
        return sb.toString();
    }

    private static void split(String v, TreeSet<String> out) {
        if (v == null || v.isEmpty()) return;
        out.addAll(new ArrayList<>(Arrays.asList(v.split(","))));
    }
}
