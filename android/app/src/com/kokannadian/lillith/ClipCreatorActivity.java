package com.kokannadian.lillith;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.view.View;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Rect;
import android.net.Uri;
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
    private boolean madeFromUpload;
    static final String UPLOAD_SOURCE = "uploaded video";

    // Video upload (added): frames from a video picked with the system file picker.
    private static final int REQ_PICK_VIDEO = 41;
    private List<Bitmap> uploaded;
    private String uploadedBackground = "";
    private boolean useUploaded;
    private volatile boolean importCancel;
    private volatile boolean importing;
    private volatile boolean modelBusy;
    private Button cancelImport;
    private Button planModel;
    private CheckBox useUploadBox;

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
        ClipCreatorVideo.cleanTemp(this);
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

        addUploadUi(col);

        col.addView(label("Or type a short request (slow, fast, reverse, ping-pong, loop, zoom, join)"));
        request = new EditText(this);
        request.setSingleLine(true);
        col.addView(request);
        Button apply = new Button(this);
        apply.setText("Use request");
        apply.setOnClickListener(v -> applyRequest());
        col.addView(apply);
        planModel = new Button(this);
        planModel.setText("Plan request with the phone's local model");
        planModel.setOnClickListener(v -> planWithModel());
        col.addView(planModel);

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
    @Override protected void onDestroy() {
        super.onDestroy();
        ui.removeCallbacks(anim);
        importCancel = true;
        freeMade();
        freeUploaded();
        ClipCreatorVideo.cleanTemp(this);
    }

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
        String why = ClipCreatorUpload.refusal(request.getText().toString(), footageInUse());
        if (why != null) { status.setText(why); return; }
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
        boolean up = useUploaded && uploaded != null && !uploaded.isEmpty();
        if (names.isEmpty() && !up) return;
        String a = up ? UPLOAD_SOURCE : names.isEmpty() ? null : names.get(Math.max(0, first.getSelectedItemPosition()));
        if (a == null) return;
        int sp = second.getSelectedItemPosition();
        String bName = sp > 0 && sp - 1 < names.size() ? names.get(sp - 1) : null;
        ClipCreatorPlan.Recipe r = uiRecipe();
        String typed = request.getText().toString().trim();
        boolean footage = up || isUploadedClip(a) || (r.join && bName != null && isUploadedClip(bName));
        if (!typed.isEmpty()) {
            String why = ClipCreatorUpload.refusal(typed, footage);
            if (why != null) { status.setText(why); return; }
        }
        if (r.join && bName == null) { status.setText("Pick a second clip to join."); return; }
        try {
            Src A = up ? uploadedSrc() : load(a);
            List<Bitmap> out = new ArrayList<>();
            int[] order = ClipCreatorPlan.order(A.frames.size(), r);
            for (int i : order) out.add(zoomFrame(A.frames.get(i), r.zoom));
            madeFps = A.fps;
            madeBaseline = A.baseline;
            madeSources = a;
            String[] rules = artRules(a);
            madeSeverity = Integer.parseInt(rules[0]);
            madeTags = rules[1];
            madeFromUpload = footage;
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
                + "\n\nIt is added to \"Pick a clip\". Her existing clips stay as they are."
                + (madeFromUpload ? "\n\nThis clip uses your uploaded video. Only save it if everyone shown is an adult and you have the right to use the video." : "");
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
            if (madeFromUpload) meta.put("from_upload", true);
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

    // ---------------- video upload (added) ----------------

    private void addUploadUi(LinearLayout col) {
        col.addView(label("Or make a clip from a video on this phone"));
        col.addView(label("Pick a video with the phone's file picker. It is read on this phone only, and its location, "
                + "device details and file name are not kept. Limits: up to " + (ClipCreatorUpload.MAX_BYTES / (1024 * 1024))
                + " MB, " + (ClipCreatorUpload.MAX_DURATION_MS / 1000) + " seconds, " + ClipCreatorUpload.MAX_SIDE
                + " pixels a side, " + ClipCreatorUpload.MAX_FRAMES + " frames."));
        col.addView(label(ClipCreatorUpload.BG_NOTE));
        col.addView(label("Only use videos where everyone shown is an adult, and that you have the right to use. "
                + "Videos of minors or anyone young-looking, and sexual videos of real people, must not be used. "
                + "The phone does not check this automatically; you confirm it with a tap."));
        Button pick = new Button(this);
        pick.setText("Pick a video…");
        pick.setOnClickListener(v -> confirmThenPick());
        col.addView(pick);
        cancelImport = new Button(this);
        cancelImport.setText("Cancel video import");
        cancelImport.setVisibility(View.GONE);
        cancelImport.setOnClickListener(v -> { importCancel = true; status.setText("Cancelling video import…"); });
        col.addView(cancelImport);
        useUploadBox = new CheckBox(this);
        useUploadBox.setText("Use the uploaded video as the first clip");
        useUploadBox.setEnabled(false);
        useUploadBox.setOnCheckedChangeListener((b, on) -> useUploaded = on);
        col.addView(useUploadBox);
    }

    /** Desktop rule: a tap confirms everyone shown is an adult and the user has the right to use the video. */
    private void confirmThenPick() {
        if (importing) { status.setText("A video import is already running."); return; }
        final Spinner bg = spinner(Arrays.asList("Keep the background", "Plain background: make it transparent",
                "Green screen: make it transparent", "Keep transparency if the video has it"));
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        int pad = (int) (16 * getResources().getDisplayMetrics().density);
        box.setPadding(pad, pad, pad, 0);
        box.addView(label("Background"));
        box.addView(bg);
        box.addView(label(ClipCreatorUpload.BG_NOTE));
        new AlertDialog.Builder(this)
                .setTitle("Before picking a video")
                .setMessage("Confirm that everyone shown in the video is an adult, and that you have the right to use it.\n\n"
                        + "Don't use videos of minors or anyone young-looking, or sexual videos of real people. "
                        + "The phone can't check this for you.")
                .setView(box)
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Everyone is an adult and I have the right", (d, w) -> openPicker(bg.getSelectedItemPosition()))
                .show();
    }

    private int pendingBg = ClipCreatorUpload.BG_KEEP;

    private void openPicker(int bgMode) {
        pendingBg = bgMode;
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("video/*");
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try {
            startActivityForResult(i, REQ_PICK_VIDEO);
        } catch (RuntimeException e) {
            status.setText("No file picker is available on this phone.");
        }
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req != REQ_PICK_VIDEO) return;
        if (res != RESULT_OK || data == null || data.getData() == null) { status.setText("No video picked."); return; }
        importVideo(data.getData(), pendingBg);
    }

    private void importVideo(final Uri uri, final int bgMode) {
        if (importing) return;
        long size = ClipCreatorVideo.reportedSize(getContentResolver(), uri);
        if (size > ClipCreatorUpload.MAX_BYTES) {
            status.setText("That video is larger than " + (ClipCreatorUpload.MAX_BYTES / (1024 * 1024)) + " MB.");
            return;
        }
        importing = true;
        importCancel = false;
        cancelImport.setVisibility(View.VISIBLE);
        status.setText("Reading the video…");
        final Context app = getApplicationContext();
        new Thread(() -> {
            File tmp = null;
            ClipCreatorVideo.Result result = null;
            String error = null;
            boolean cancelled = false;
            ClipCreatorVideo.Cancel cancel = new ClipCreatorVideo.Cancel() {
                @Override public boolean cancelled() { return importCancel; }
                @Override public void progress(int done, int total) {
                    ui.post(() -> { if (importing) status.setText("Reading the video… frame " + done + " of " + total); });
                }
            };
            try {
                tmp = ClipCreatorVideo.copyToTemp(app, uri, cancel);
                result = ClipCreatorVideo.decode(tmp, bgMode, cancel);
            } catch (ClipCreatorVideo.Cancelled c) {
                cancelled = true;
            } catch (IOException | RuntimeException | OutOfMemoryError e) {
                error = e instanceof OutOfMemoryError ? "not enough memory for that video" : e.getMessage();
            } finally {
                if (tmp != null && !tmp.delete() && tmp.exists()) tmp.deleteOnExit();
            }
            final ClipCreatorVideo.Result fr = result;
            final String ferr = error;
            final boolean fcancel = cancelled;
            ui.post(() -> finishImport(fr, ferr, fcancel));
        }, "clip-creator-video").start();
    }

    private void finishImport(ClipCreatorVideo.Result r, String error, boolean cancelled) {
        importing = false;
        cancelImport.setVisibility(View.GONE);
        if (cancelled || importCancel) {
            if (r != null) ClipCreatorVideo.recycle(r.frames);
            status.setText("Video import cancelled. Nothing was kept.");
            return;
        }
        if (r == null) {
            status.setText("Couldn't use that video: " + (error == null ? "unknown error" : error));
            return;
        }
        freeUploaded();
        uploaded = new ArrayList<>(r.frames);
        uploadedBackground = r.background;
        useUploadBox.setEnabled(true);
        useUploadBox.setChecked(true);
        useUploaded = true;
        String bg;
        switch (uploadedBackground) {
            case "plain": bg = "The plain background was made transparent."; break;
            case "green": bg = "The green background was made transparent."; break;
            case "alpha": bg = "The video's transparency was kept."; break;
            case "not plain": bg = "The background isn't plain, so it was kept. The phone can't cut a person out of a busy background."; break;
            case "not green": bg = "The background isn't a plain green screen, so it was kept."; break;
            case "no transparency": bg = "The phone's decoder gave no transparency for this video, so the background was kept."; break;
            case "partly": bg = "The background could only be made transparent on some frames."; break;
            default: bg = "The background was kept.";
        }
        status.setText("Video read: " + uploaded.size() + " frames. " + bg + " Tap Preview.");
    }

    private void freeUploaded() {
        if (uploaded != null) ClipCreatorVideo.recycle(uploaded);
        uploaded = null;
    }

    private Src uploadedSrc() {
        Src s = new Src();
        s.w = ClipCreatorUpload.CANVAS;
        s.h = ClipCreatorUpload.CANVAS;
        s.fps = ClipCreatorUpload.FPS;
        s.baseline = ClipCreatorUpload.BASELINE;
        // Copies: the preview recycles its frames, and the uploaded frames must stay usable.
        for (Bitmap b : uploaded) s.frames.add(b.copy(Bitmap.Config.ARGB_8888, false));
        return s;
    }

    /** True when a saved clip was made from an uploaded video (marked in its own json). */
    private boolean isUploadedClip(String n) {
        File js = new File(new File(userDir(), n), n + ".json");
        if (!js.isFile()) return false;
        try { return new JSONObject(readText(js)).optBoolean("from_upload", false); } catch (Exception e) { return false; }
    }

    private boolean footageInUse() {
        if (useUploaded && uploaded != null && !uploaded.isEmpty()) return true;
        if (names.isEmpty()) return false;
        String a = names.get(Math.max(0, Math.min(names.size() - 1, first.getSelectedItemPosition())));
        if (isUploadedClip(a)) return true;
        int sp = second.getSelectedItemPosition();
        return join.isChecked() && sp > 0 && sp - 1 < names.size() && isUploadedClip(names.get(sp - 1));
    }

    // ---------------- planning with the phone's local model (added) ----------------

    /**
     * Asks the model the app already has loaded (LocalLlm, in-process, no network) for a plan,
     * reads it strictly, and falls back to the keyword reading when the model is missing, busy
     * with chat, or answers with anything but a valid plan. Never loads or downloads a model.
     */
    private void planWithModel() {
        final String typed = request.getText().toString().trim();
        if (typed.isEmpty()) { status.setText("Type a request first."); return; }
        String why = ClipCreatorUpload.refusal(typed, footageInUse());
        if (why != null) { status.setText(why); return; }
        if (modelBusy) return;
        final ClipCreatorPlan.Recipe base = uiRecipe();
        String path = Prefs.modelPath(this);
        if (path == null || !new File(path).isFile() || !LocalLlm.loaded(path) || ChatActivity.generating()) {
            fallbackPlan(base, path == null || !LocalLlm.loaded(path) ? "no local model is loaded" : "chat is using the model");
            return;
        }
        modelBusy = true;
        planModel.setEnabled(false);
        status.setText("Asking the local model…");
        final String p = path;
        final Context app = getApplicationContext();
        new Thread(() -> {
            String reply = null, problem = null;
            try {
                LocalLlm llm = LocalLlm.get(app, p, ModelConfig.active(app));
                ModelConfig cfg = ModelConfig.active(app).copy();
                cfg.maxTokens = 80;
                cfg.temperature = 0.2f;
                List<String[]> turns = new ArrayList<>();
                turns.add(new String[] {"system", ClipCreatorUpload.MODEL_SYSTEM});
                turns.add(new String[] {"user", typed.length() > ClipCreatorPlan.MAX_REQUEST ? typed.substring(0, ClipCreatorPlan.MAX_REQUEST) : typed});
                LocalLlm.Reply rr = llm.chat(turns, cfg, soFar -> !ChatActivity.generating());
                if (rr.stopped) problem = "chat needed the model";
                else if (rr.failed) problem = "the model failed";
                else reply = rr.text;
            } catch (Exception | LinkageError e) {
                problem = "the model isn't available";
            }
            final String fr = reply, fp = problem;
            ui.post(() -> {
                modelBusy = false;
                planModel.setEnabled(true);
                ClipCreatorPlan.Recipe plan = fp == null ? ClipCreatorUpload.parseModelPlan(fr, base) : null;
                if (plan == null) { fallbackPlan(base, fp != null ? fp : "the model's answer wasn't a valid plan"); return; }
                String again = ClipCreatorUpload.refusal(request.getText().toString(), footageInUse());
                if (again != null) { status.setText(again); return; }
                showRecipe(plan);
                status.setText("Local model planned: " + plan.describe() + ". Tap Preview.");
            });
        }, "clip-creator-plan").start();
    }

    private void fallbackPlan(ClipCreatorPlan.Recipe base, String why) {
        ClipCreatorPlan.Recipe r = ClipCreatorPlan.fromRequest(request.getText().toString(), base);
        if (r == null) { status.setText("Refused: only adult characters. Requests involving minors or young-looking characters aren't made."); return; }
        showRecipe(r);
        status.setText("Used the keyword reading (" + why + "): " + r.describe() + ". Tap Preview.");
    }

    private void showRecipe(ClipCreatorPlan.Recipe r) {
        speed.setSelection(r.speed < 1f ? 1 : r.speed > 1f ? 2 : 0);
        reverse.setChecked(r.reverse);
        pingPong.setChecked(r.pingPong);
        zoom.setSelection(r.zoom >= 2f ? 3 : r.zoom >= 1.5f ? 2 : r.zoom > 1f ? 1 : 0);
        join.setChecked(r.join);
    }
}
