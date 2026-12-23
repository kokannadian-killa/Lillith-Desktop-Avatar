package com.kokannadian.lillith;

import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import com.kokannadian.lillith.swarm.DeviceAccess;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/** Android glue for {@link DeviceAccess}: saved switches, picked folders (SAF), apps and Termux. */
public final class DeviceAccessHost {
    private static final String KEY_TREES = "device_access_trees";
    private static DeviceAccess access;

    private DeviceAccessHost() {}

    public static synchronized DeviceAccess access(Context c) {
        if (access == null) {
            Context app = c.getApplicationContext();
            access = new DeviceAccess(new File(new File(app.getFilesDir(), "swarm"), "audit.log"),
                    new PrefSettings(app), new AndroidBackend(app));
        }
        return access;
    }

    /** Stop all for device access (called from the Device access screen and the swarm's Stop all). */
    public static void stopAll(Context c) {
        access(c).stopAll();
    }

    static final class PrefSettings implements DeviceAccess.Settings {
        private final Context app;
        PrefSettings(Context app) { this.app = app; }
        public boolean get(String key, boolean def) { return Prefs.get(app).getBoolean(key, def); }
        public void set(String key, boolean v) { Prefs.get(app).edit().putBoolean(key, v).apply(); }
        public List<String> trees() {
            Set<String> s = Prefs.get(app).getStringSet(KEY_TREES, Collections.<String>emptySet());
            List<String> l = new ArrayList<>(s);
            Collections.sort(l);
            return l;
        }
    }

    /** Remembers a folder picked with ACTION_OPEN_DOCUMENT_TREE (after taking persistable access). */
    public static void addTree(Context c, Uri tree) {
        SharedPreferences p = Prefs.get(c);
        Set<String> s = new LinkedHashSet<>(p.getStringSet(KEY_TREES, Collections.<String>emptySet()));
        s.add(tree.toString());
        p.edit().putStringSet(KEY_TREES, s).apply();
    }

    public static void forgetTree(Context c, String tree) {
        SharedPreferences p = Prefs.get(c);
        Set<String> s = new LinkedHashSet<>(p.getStringSet(KEY_TREES, Collections.<String>emptySet()));
        s.remove(tree);
        p.edit().putStringSet(KEY_TREES, s).apply();
        try {
            c.getContentResolver().releasePersistableUriPermission(Uri.parse(tree),
                    Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        } catch (RuntimeException ignored) {
        }
    }

    public static List<String> trees(Context c) {
        return new PrefSettings(c.getApplicationContext()).trees();
    }

    static final class AndroidBackend implements DeviceAccess.Backend {
        private final Context app;
        AndroidBackend(Context app) { this.app = app; }

        private static final String[] PROJ = {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE};

        private Uri rootDoc(String tree) {
            Uri t = Uri.parse(tree);
            return DocumentsContract.buildDocumentUriUsingTree(t, DocumentsContract.getTreeDocumentId(t));
        }

        /** Walks the relative path segment by segment from the picked folder's root. */
        private Uri find(String tree, String rel) throws Exception {
            Uri cur = rootDoc(tree);
            if (rel == null || rel.isEmpty()) return cur;
            for (String seg : rel.split("/")) {
                Uri kids = DocumentsContract.buildChildDocumentsUriUsingTree(Uri.parse(tree),
                        DocumentsContract.getDocumentId(cur));
                Uri next = null;
                try (Cursor c = app.getContentResolver().query(kids, PROJ, null, null, null)) {
                    if (c == null) throw new Exception("can't list the folder");
                    while (c.moveToNext()) {
                        if (seg.equals(c.getString(1))) {
                            // The card names one item, so never guess between two with the same name.
                            if (next != null) throw new Exception("two items here are both named " + seg + "; rename one first");
                            next = DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), c.getString(0));
                        }
                    }
                }
                if (next == null) return null;
                cur = next;
            }
            return cur;
        }

        private boolean isDir(Uri doc) {
            try (Cursor c = app.getContentResolver().query(doc, PROJ, null, null, null)) {
                return c != null && c.moveToFirst()
                        && DocumentsContract.Document.MIME_TYPE_DIR.equals(c.getString(2));
            }
        }

        public List<String> list(String tree, String rel) throws Exception {
            Uri dir = find(tree, rel);
            if (dir == null) throw new Exception("no such folder: " + rel);
            Uri kids = DocumentsContract.buildChildDocumentsUriUsingTree(Uri.parse(tree),
                    DocumentsContract.getDocumentId(dir));
            List<String> out = new ArrayList<>();
            try (Cursor c = app.getContentResolver().query(kids, PROJ, null, null, null)) {
                if (c == null) throw new Exception("can't list the folder");
                while (c.moveToNext()) {
                    boolean d = DocumentsContract.Document.MIME_TYPE_DIR.equals(c.getString(2));
                    out.add(c.getString(1) + (d ? "/" : ""));
                }
            }
            Collections.sort(out);
            return out;
        }

        public boolean exists(String tree, String rel) throws Exception {
            return find(tree, rel) != null;
        }

        public String read(String tree, String rel) throws Exception {
            Uri f = find(tree, rel);
            if (f == null) throw new Exception("no such file: " + rel);
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            try (InputStream in = app.getContentResolver().openInputStream(f)) {
                byte[] buf = new byte[8192];
                int n;
                while (in != null && (n = in.read(buf)) > 0 && bos.size() <= DeviceAccess.MAX_READ) bos.write(buf, 0, n);
            }
            return new String(bos.toByteArray(), StandardCharsets.UTF_8);
        }

        private Uri parentOf(String tree, String rel, String[] name) throws Exception {
            int i = rel.lastIndexOf('/');
            name[0] = i < 0 ? rel : rel.substring(i + 1);
            Uri p = find(tree, i < 0 ? "" : rel.substring(0, i));
            if (p == null) throw new Exception("the folder for " + rel + " does not exist");
            return p;
        }

        public void write(String tree, String rel, String content, boolean overwrite) throws Exception {
            Uri f;
            if (overwrite) {
                f = find(tree, rel);
                if (f == null) throw new Exception("no such file: " + rel);
            } else {
                String[] name = new String[1];
                Uri parent = parentOf(tree, rel, name);
                f = DocumentsContract.createDocument(app.getContentResolver(), parent, "application/octet-stream", name[0]);
                if (f == null) throw new Exception("couldn't create " + rel);
            }
            try (OutputStream out = app.getContentResolver().openOutputStream(f, "wt")) {
                if (out == null) throw new Exception("couldn't open " + rel + " for writing");
                out.write(content.getBytes(StandardCharsets.UTF_8));
            }
        }

        public void delete(String tree, String rel) throws Exception {
            Uri f = find(tree, rel);
            if (f == null) throw new Exception("no such file: " + rel);
            if (isDir(f)) throw new Exception(rel + " is a folder; only single files can be deleted here");
            if (!DocumentsContract.deleteDocument(app.getContentResolver(), f)) throw new Exception("couldn't delete " + rel);
        }

        public List<String> apps() {
            PackageManager pm = app.getPackageManager();
            Intent main = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
            List<String> out = new ArrayList<>();
            for (ResolveInfo ri : pm.queryIntentActivities(main, 0)) {
                out.add(ri.loadLabel(pm) + "  (" + ri.activityInfo.packageName + ")");
            }
            Collections.sort(out, String.CASE_INSENSITIVE_ORDER);
            return out;
        }

        public void openApp(String pkg) throws Exception {
            Intent i = app.getPackageManager().getLaunchIntentForPackage(pkg);
            if (i == null) throw new Exception("no launchable app " + pkg);
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            app.startActivity(i);
        }

        public String termuxProblem() {
            try {
                app.getPackageManager().getPackageInfo("com.termux", 0);
            } catch (PackageManager.NameNotFoundException e) {
                return "Termux is not installed. Install Termux (from F-Droid or GitHub), then grant Lillith the "
                        + "\"Run commands in Termux\" permission and set allow-external-apps=true in ~/.termux/termux.properties.";
            }
            if (app.checkSelfPermission("com.termux.permission.RUN_COMMAND") != PackageManager.PERMISSION_GRANTED) {
                return "Lillith doesn't have the \"Run commands in Termux\" permission. Grant it in Android Settings > "
                        + "Apps > Lillith > Permissions (Additional permissions), and set allow-external-apps=true in "
                        + "~/.termux/termux.properties.";
            }
            return null;
        }

        public void termux(String command, String workdir) throws Exception {
            Intent i = new Intent("com.termux.RUN_COMMAND");
            i.setClassName("com.termux", "com.termux.app.RunCommandService");
            i.putExtra("com.termux.RUN_COMMAND_PATH", "/data/data/com.termux/files/usr/bin/bash");
            i.putExtra("com.termux.RUN_COMMAND_ARGUMENTS", new String[] {"-c", command});
            i.putExtra("com.termux.RUN_COMMAND_WORKDIR", workdir);
            i.putExtra("com.termux.RUN_COMMAND_BACKGROUND", true);
            i.putExtra("com.termux.RUN_COMMAND_COMMAND_LABEL", "Lillith (approved by you)");
            try {
                if (app.startService(i) == null) throw new Exception("Termux did not accept the command");
            } catch (RuntimeException e) {
                throw new Exception("Termux refused the command (" + e.getMessage() + "). Check that allow-external-apps=true "
                        + "is set in ~/.termux/termux.properties and restart Termux.");
            }
        }
    }
}
