package com.kokannadian.lillith;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.FileInputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.TreeSet;

/**
 * Phone clip creator: pick one or two of her clips, choose speed / reverse / ping-pong /
 * zoom / join (or type a short request), preview, then save as a NEW clip after a tap on
 * an approval card. Everything stays in app-private storage (filesDir/user-clips); built-in
 * clips are only read. Saved clips are merged add-only by the engine at load.
 */
public final class ClipCreatorActivity extends Activity {
    static final String USER_DIR = "user-clips";
    static final String USER_MANIFEST = "user_manifest.toml";

    private final List<String> names = new ArrayList<>();
    private Spinner first, second, speed, zoom;
    private CheckBox reverse, pingPong, join;
    private EditText request;
    private TextView status;
    private ImageView preview;
    private Button save;
    private final Handler ui = new Handler(Looper.getMainLooper());

    private List<Bitmap> made;
    private float madeFps = 12f;
    private Integer madeBaseline;
    private String madeDesc = "", madeSources = "";
    private int madeSeverity;
    private String madeTags = "";
    private int frame;

    private final Runnable anim = new Runnable() {
        @Override public void run() {
            if (made == null || made.isEmpty()) return;
            frame = (frame + 1) % made.size();
            preview.setImageBitmap(made.get(frame));
            ui.postDelayed(this, Math.max(20, (long) (1000f / madeFps)));
        }
    };

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        setTitle("Clip creator");
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        int pad = (int) (12 * getResources().getDisplayMetrics().density);
        col.setPadding(pad, pad, pad, pad);

        listClips();
        col.addView(label("Make a new clip from her clips. Everything stays on this phone, and her original clips are never changed."));
        col.addView(label("First clip"));
        first = spinner(names);
        col.addView(first);
        List<String> withNone = new ArrayList<>();
        withNone.add("(none)");
        withNone.addAll(names);
        col.addView(label("Second clip (only for join)"));
        second = spinner(withNone);
        col.addView(second);

        col.addView(label("Speed"));
        speed = spinner(Arrays.asList("Normal", "Slow (half speed)", "Fast (double speed)"));
        col.addView(speed);
        reverse = new CheckBox(this); reverse.setText("Reverse"); col.addView(reverse);
        pingPong = new CheckBox(this); pingPong.setText("Ping-pong loop (forward, then back)"); col.addView(pingPong);
        col.addView(label("Zoom"));
        zoom = spinner(Arrays.asList("No zoom", "Zoom x1.25", "Zoom x1.5", "Zoom x2"));
        col.addView(zoom);
        join = new CheckBox(this); join.setText("Join: play the second clip after the first"); col.addView(join);

        col.addView(label("Or type a short request (slow, fast, reverse, ping-pong, loop, zoom, join)"));
        request = new EditText(this);
        request.setSingleLine(true);
        col.addView(request);
        Button apply = new Button(this);
        apply.setText("Use request");
        apply.setOnClickListener(v -> applyRequest());
        col.addView(apply);

        Button prev = new Button(this);
        prev.setText("Preview");
        prev.setOnClickListener(v -> makePreview());
        col.addView(prev);
        preview = new ImageView(this);
        preview.setAdjustViewBounds(true);
        col.addView(preview, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, (int) (320 * getResources().getDisplayMetrics().density)));

        save = new Button(this);
        save.setText("Save as new clip…");
        save.setEnabled(false);
        save.setOnClickListener(v -> approveSave());
        col.addView(save);
        status = label(names.isEmpty() ? "No clips found yet. Open Lillith setup first so her clips are unpacked." : names.size() + " clips available.");
        col.addView(status);

        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
    }

    @Override protected void onPause() { super.onPause(); ui.removeCallbacks(anim); }
    @Override protected void onDestroy() { super.onDestroy(); ui.removeCallbacks(anim); freeMade(); }

    private TextView label(String s) { TextView t = new TextView(this); t.setText(s); t.setPadding(0, 12, 0, 4); return t; }

    private Spinner spinner(List<String> items) {
        Spinner s = new Spinner(this);
        s.setAdapter(new ArrayAdapter<>(this, android.R.layout.simple_spinner_dropdown_item, items));
        return s;
    }

    private File generated() { return new File(getFilesDir(), "generated"); }
    private File userDir() { return new File(getFilesDir(), USER_DIR); }

    private void listClips() {
        TreeSet<String> set = new TreeSet<>();
        for (File root : new File[] {generated(), userDir()}) {
            File[] ds = root.listFiles();
            if (ds == null) continue;
            for (File d : ds) {
                String n = d.getName();
                if (d.isDirectory() && ClipCreatorPlan.validClipName(n)
                        && new File(d, n + "_sheet.png").isFile() && !ClipCreatorPlan.mentionsMinor(n)) set.add(n);
            }
        }
        names.clear();
        names.addAll(set);
    }

    private File clipDir(String n) {
        File u = new File(userDir(), n);
        return u.isDirectory() ? u : new File(generated(), n);
    }

    private void applyRequest() {
        ClipCreatorPlan.Recipe base = uiRecipe();
        ClipCreatorPlan.Recipe r = ClipCreatorPlan.fromRequest(request.getText().toString(), base);
        if (r == null) { status.setText("Refused: only adult characters. Requests involving minors or young-looking characters aren't made."); return; }
        speed.setSelection(r.speed < 1f ? 1 : r.speed > 1f ? 2 : 0);
        reverse.setChecked(r.reverse);
        pingPong.setChecked(r.pingPong);
        zoom.setSelection(r.zoom >= 2f ? 3 : r.zoom >= 1.5f ? 2 : r.zoom > 1f ? 1 : 0);
        join.setChecked(r.join);
        status.setText("Request read as: " + r.describe() + ". Tap Preview.");
    }

    private ClipCreatorPlan.Recipe uiRecipe() {
        ClipCreatorPlan.Recipe r = new ClipCreatorPlan.Recipe();
        int s = speed.getSelectedItemPosition();
        r.speed = s == 1 ? 0.5f : s == 2 ? 2f : 1f;
        r.reverse = reverse.isChecked();
        r.pingPong = pingPong.isChecked();
        int z = zoom.getSelectedItemPosition();
        r.zoom = z == 1 ? 1.25f : z == 2 ? 1.5f : z == 3 ? 2f : 1f;
        r.join = join.isChecked();
        return r;
    }

    /** One clip's frames cut from its horizontal sheet. */
    private static final class Src {
        List<Bitmap> frames = new ArrayList<>();
        int w, h;
        float fps = 12f;
        Integer baseline;
    }

    private Src load(String n) throws IOException {
        File d = clipDir(n);
        Src s = new Src();
        int count = 0;
        File js = new File(d, n + ".json");
        if (js.isFile()) {
            try {
                JSONObject o = new JSONObject(readText(js));
                s.w = o.optInt("frame_width", o.optInt("canvas_w", 0));
                s.h = o.optInt("frame_height", o.optInt("canvas_h", 0));
                count = o.optInt("frame_count", 0);
                s.fps = (float) o.optDouble("fps", 12.0);
                if (o.has("baseline_y")) s.baseline = o.optInt("baseline_y");
            } catch (Exception e) { throw new IOException("can't read " + n + " info"); }
        }
        Bitmap sheet = BitmapFactory.decodeFile(new File(d, n + "_sheet.png").getAbsolutePath());
        if (sheet == null) throw new IOException("can't open " + n);
        if (s.h <= 0) s.h = sheet.getHeight();
        if (s.w <= 0) s.w = s.h;
        if (count <= 0) count = sheet.getWidth() / s.w;
        count = Math.min(count, sheet.getWidth() / s.w);
        if (count <= 0 || count > 400 || s.w > 1024 || s.h > 1024) { sheet.recycle(); throw new IOException(n + " has an unsupported size"); }
        for (int i = 0; i < count; i++) s.frames.add(Bitmap.createBitmap(sheet, i * s.w, 0, s.w, s.h));
        sheet.recycle();
        return s;
    }

    private void makePreview() {
        if (names.isEmpty()) return;
        String a = names.get(first.getSelectedItemPosition());
        int sp = second.getSelectedItemPosition();
        String bName = sp > 0 ? names.get(sp - 1) : null;
        ClipCreatorPlan.Recipe r = uiRecipe();
        String typed = request.getText().toString().trim();
        if (!typed.isEmpty() && ClipCreatorPlan.mentionsMinor(typed)) {
            status.setText("Refused: only adult characters. Requests involving minors or young-looking characters aren't made.");
            return;
        }
        if (r.join && bName == null) { status.setText("Pick a second clip to join."); return; }
        try {
            Src A = load(a);
            List<Bitmap> out = new ArrayList<>();
            int[] order = ClipCreatorPlan.order(A.frames.size(), r);
            for (int i : order) out.add(zoomFrame(A.frames.get(i), r.zoom));
            madeFps = A.fps;
            madeBaseline = A.baseline;
            madeSources = a;
            String[] rules = artRules(a);
            madeSeverity = Integer.parseInt(rules[0]);
            madeTags = rules[1];
            if (r.join) {
                Src B = load(bName);
                madeSeverity = Math.max(madeSeverity, Integer.parseInt(artRules(bName)[0]));
                ClipCreatorPlan.Recipe rb = r.copy();
                rb.join = false;
                for (int i : ClipCreatorPlan.order(B.frames.size(), rb)) {
                    Bitmap f = zoomFrame(B.frames.get(i), r.zoom);
                    if (f.getWidth() != A.w || f.getHeight() != A.h) {
                        f = Bitmap.createScaledBitmap(f, A.w, A.h, true);
                    }
                    out.add(f);
                }
                madeSources = a + " + " + bName;
            }
            if (out.size() > ClipCreatorPlan.MAX_OUT_FRAMES) {
                int[] keep = ClipCreatorPlan.cap(range(out.size()), ClipCreatorPlan.MAX_OUT_FRAMES);
                List<Bitmap> trimmed = new ArrayList<>();
                for (int i : keep) trimmed.add(out.get(i));
                out = trimmed;
            }
            freeMade();
            made = out;
            madeDesc = r.describe();
            frame = 0;
            ui.removeCallbacks(anim);
            preview.setImageBitmap(made.get(0));
            ui.postDelayed(anim, 80);
            save.setEnabled(true);
            status.setText("Preview: " + madeSources + " → " + madeDesc + ", " + made.size() + " frames.");
        } catch (IOException | RuntimeException | OutOfMemoryError e) {
            status.setText("Couldn't make the preview: " + e.getMessage());
        }
    }

    private static int[] range(int n) { int[] a = new int[n]; for (int i = 0; i < n; i++) a[i] = i; return a; }

    /** Centered zoom that keeps the feet line: crops a centered window and scales it back. */
    private static Bitmap zoomFrame(Bitmap f, float z) {
        if (z <= 1.001f) return f;
        int w = f.getWidth(), h = f.getHeight();
        int cw = Math.round(w / z), ch = Math.round(h / z);
        int x = (w - cw) / 2, y = h - ch; // keep the bottom (feet) in view
        Bitmap out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(out);
        Paint p = new Paint(Paint.FILTER_BITMAP_FLAG);
        c.drawBitmap(f, new Rect(x, y, x + cw, y + ch), new Rect(0, 0, w, h), p);
        return out;
    }

    private void freeMade() {
        if (made != null) for (Bitmap b : made) if (b != null && !b.isRecycled()) b.recycle();
        made = null;
    }

    private void approveSave() {
        if (made == null || made.isEmpty()) return;
        TreeSet<String> taken = new TreeSet<>(names);
        File[] ud = userDir().listFiles();
        if (ud != null) for (File f : ud) taken.add(f.getName());
        final String name = ClipCreatorPlan.newName(madeSources.replace(" + ", "_"), taken);
        final List<Bitmap> frames = made;
        String msg = "Save a new clip named \"" + name + "\"?\n\nFrom: " + madeSources
                + "\nChanges: " + madeDesc + "\nFrames: " + frames.size()
                + "\n\nIt is added to \"Pick a clip\". Her existing clips stay as they are.";
        new AlertDialog.Builder(this)
                .setTitle("Approve new clip")
                .setMessage(msg)
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Save", (d, w) -> saveClip(name, frames))
                .show();
    }

    private void saveClip(String name, List<Bitmap> frames) {
        try {
            File root = userDir();
            File[] existing = root.listFiles(File::isDirectory);
            if (existing != null && existing.length >= ClipCreatorPlan.MAX_SAVED) throw new IOException("limit of " + ClipCreatorPlan.MAX_SAVED + " saved clips reached");
            if (!root.isDirectory() && !root.mkdirs()) throw new IOException("can't create clip folder");
            // The big allocation comes before the folder, so running out of memory leaves nothing behind.
            int w = frames.get(0).getWidth(), h = frames.get(0).getHeight();
            Bitmap sheet = Bitmap.createBitmap(w * frames.size(), h, Bitmap.Config.ARGB_8888);
            File dir = new File(root, name);
            if (!dir.mkdir()) throw new IOException("a clip named " + name + " already exists");
            Canvas c = new Canvas(sheet);
            for (int i = 0; i < frames.size(); i++) c.drawBitmap(frames.get(i), i * w, 0, null);
            File png = new File(dir, name + "_sheet.png");
            try (FileOutputStream fo = new FileOutputStream(png)) {
                if (!sheet.compress(Bitmap.CompressFormat.PNG, 100, fo)) throw new IOException("can't write the sheet");
            } finally { sheet.recycle(); }
            JSONObject meta = new JSONObject();
            meta.put("name", name);
            meta.put("frame_count", frames.size());
            meta.put("frame_width", w);
            meta.put("frame_height", h);
            meta.put("fps", madeFps);
            meta.put("loop", true);
            if (madeBaseline != null) meta.put("baseline_y", madeBaseline.intValue());
            meta.put("made_from", madeSources);
            meta.put("changes", madeDesc);
            writeText(new File(dir, name + ".json"), meta.toString(2));
            File mf = new File(root, USER_MANIFEST);
            String old = mf.isFile() ? readText(mf) : "";
            if (!old.contains("[clips." + name + "]")) {
                writeText(mf, old + ClipCreatorPlan.manifestEntry(name, png.getAbsolutePath(), frames.size(), w, h, madeFps, madeBaseline, null, madeSeverity, madeTags));
            }
            reloadOverlay();
            listClips();
            status.setText("Saved \"" + name + "\". Pick it under Settings → Pick a clip.");
            Toast.makeText(this, "Saved " + name, Toast.LENGTH_LONG).show();
            save.setEnabled(false);
        } catch (OutOfMemoryError e) {
            status.setText("Couldn't save: this clip is too big for the phone's memory. Try one clip instead of two.");
        } catch (Exception e) {
            status.setText("Couldn't save: " + e.getMessage());
        }
    }

    /** Restarts the overlay so the engine loads the new clip list (only if she is on screen). */
    private void reloadOverlay() {
        if (!OverlayService.running) return;
        try {
            startService(new Intent(this, OverlayService.class).setAction(OverlayService.ACTION_STOP));
            ui.postDelayed(() -> {
                try { startForegroundService(new Intent(this, OverlayService.class)); } catch (RuntimeException ignored) { }
            }, 700);
        } catch (RuntimeException ignored) { }
    }

    /** Severity and tags of a source clip from its manifest, so the new clip keeps the source's art rules. */
    private String[] artRules(String n) {
        String sev = "0", tags = "";
        try {
            File mf = new File(userDir(), n).isDirectory()
                    ? new File(userDir(), USER_MANIFEST) : new File(generated(), "manifest.toml");
            boolean in = false;
            for (String line : readText(mf).split("\n")) {
                String t = line.trim();
                if (t.startsWith("[") && !t.startsWith("[[")) { in = t.equals("[clips." + n + "]"); continue; }
                if (!in) continue;
                if (t.startsWith("severity")) sev = t.substring(t.indexOf('=') + 1).trim();
                if (t.startsWith("tags")) tags = t.substring(t.indexOf('=') + 1).trim();
            }
            if (!sev.matches("[0-5]")) sev = "0";
        } catch (IOException e) { sev = "0"; }
        return new String[] {sev, tags};
    }

    private static String readText(File f) throws IOException {
        try (InputStream in = new FileInputStream(f)) {
            ByteArrayOutputStream bo = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) > 0) bo.write(buf, 0, n);
            return new String(bo.toByteArray(), StandardCharsets.UTF_8);
        }
    }

    private static void writeText(File f, String s) throws IOException {
        File tmp = new File(f.getParentFile(), f.getName() + ".tmp");
        try (FileOutputStream fo = new FileOutputStream(tmp)) { fo.write(s.getBytes(StandardCharsets.UTF_8)); }
        if (!tmp.renameTo(f)) throw new IOException("can't write " + f.getName());
    }
}
