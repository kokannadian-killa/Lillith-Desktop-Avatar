package com.kokannadian.lillith.qsec;

/**
 * One fix a finding offers.
 *
 * <p>{@link Kind#DEEP_LINK}: opens an Android settings screen (or the system
 * uninstall dialog) where you make the change yourself; Lillith changes
 * nothing. {@link Kind#ROOT}: only offered on a rooted device; runs the exact
 * {@link #command} through {@code su -c} after you tap Run on a dialog that
 * shows it, with a backup and an audit line first ({@link RootRemedy}).
 */
public final class Fix {
    /** What kind of fix. */
    public enum Kind { DEEP_LINK, ROOT }

    public final Kind kind;
    /** Button text. */
    public final String label;
    /** DEEP_LINK: intent action (e.g. android.settings.ACCESSIBILITY_SETTINGS). */
    public final String action;
    /** DEEP_LINK: intent data (e.g. package:com.example) or null. */
    public final String data;
    /** ROOT: the exact shell command (run as {@code su -c <command>}). */
    public final String command;
    /** ROOT: the exact command that undoes it (null: can't be undone). */
    public final String undo;
    /** ROOT: what the backup keeps (previous value), shown on the dialog. */
    public final String backup;

    private Fix(Kind kind, String label, String action, String data, String command, String undo, String backup) {
        this.kind = kind;
        this.label = label;
        this.action = action;
        this.data = data;
        this.command = command;
        this.undo = undo;
        this.backup = backup;
    }

    /** A settings / system-dialog link. */
    public static Fix link(String label, String action, String data) {
        return new Fix(Kind.DEEP_LINK, label, action, data, null, null, null);
    }

    /** A root-tier fix. */
    public static Fix root(String label, String command, String undo, String backup) {
        return new Fix(Kind.ROOT, label, null, null, command, undo, backup);
    }

    // Settings actions (public android.provider.Settings / Intent constants, as strings
    // so the core has no android.* dependency and runs in JVM tests).
    public static final String SECURITY = "android.settings.SECURITY_SETTINGS";
    public static final String ACCESSIBILITY = "android.settings.ACCESSIBILITY_SETTINGS";
    public static final String OVERLAY = "android.settings.action.MANAGE_OVERLAY_PERMISSION";
    public static final String UNKNOWN_SOURCES = "android.settings.MANAGE_UNKNOWN_APP_SOURCES";
    public static final String APP_DETAILS = "android.settings.APPLICATION_DETAILS_SETTINGS";
    public static final String DEVELOPER = "android.settings.APPLICATION_DEVELOPMENT_SETTINGS";
    public static final String DELETE = "android.intent.action.DELETE";
    /** Device admin list (Settings > Security > Device admin apps). */
    public static final String DEVICE_ADMINS = "android.settings.SECURITY_SETTINGS";

    /** {@code package:<pkg>} data URI. */
    public static String pkg(String p) {
        return "package:" + p;
    }
}
