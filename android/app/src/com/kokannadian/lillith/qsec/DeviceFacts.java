package com.kokannadian.lillith.qsec;

import java.util.List;

/**
 * Everything the detectors read from the device. Read-only. The real one is
 * {@link AndroidFacts}; tests use a fake.
 */
public interface DeviceFacts {
    /** Whether a file or folder exists (false when hidden from apps). */
    boolean exists(String path);

    /** A system property ({@code getprop}), "" when unset or unreadable. */
    String prop(String key);

    /** Small text file contents, or null when unreadable. */
    String read(String path);

    /** SELinux mode: "Enforcing", "Permissive", "Disabled" or "" (unknown). */
    String selinux();

    /** A Settings.Global value ("" when unset), e.g. adb_enabled. */
    String global(String key);

    /** Active device admins as flattened component names (pkg/.Receiver). */
    List<String> deviceAdmins();

    /** The raw {@code enabled_accessibility_services} value ("" when none). */
    String enabledAccessibility();

    /** Installed apps. */
    List<AppInfo> apps();

    /** This app's own package (skipped where it holds overlay on purpose). */
    String selfPackage();

    /** One installed app. */
    final class AppInfo {
        public final String pkg;
        public final String label;
        public final boolean system;
        public final long firstInstall;
        public final List<String> dangerousGranted;
        public final boolean overlay;
        public final boolean installUnknown;

        public AppInfo(String pkg, String label, boolean system, long firstInstall,
                       List<String> dangerousGranted, boolean overlay, boolean installUnknown) {
            this.pkg = pkg;
            this.label = label;
            this.system = system;
            this.firstInstall = firstInstall;
            this.dangerousGranted = dangerousGranted;
            this.overlay = overlay;
            this.installUnknown = installUnknown;
        }
    }
}
