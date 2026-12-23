package com.kokannadian.lillith;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Typeface;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.util.Locale;

/**
 * Chat model screen (from setup step 3 and chat's Model button): download
 * the abliterated Dolphin 3.0 8B (recommended with 8 GB+ RAM), the standard
 * Dolphin 3.0 8B, or the 3B (small phones); switch between them, edit the
 * model file, or pick a GGUF already on the phone. Downloads start only when the user taps
 * Download; they are anonymous HTTPS from Hugging Face ({@link ModelDownload})
 * and never carry chat text.
 */
public final class ModelActivity extends Activity {
    private static final int REQ_NOTIFY = 21;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ModelDownload.Model[] models = ModelDownload.ALL;
    private TextView[] status;
    private Button[] main, delete;
    private ProgressBar[] bars;
    private TextView current;
    private final Runnable poll = new Runnable() {
        @Override
        public void run() {
            refresh();
            if (ModelService.running || ModelService.pending) ui.postDelayed(this, 500);
        }
    };

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        float dp = getResources().getDisplayMetrics().density;
        int pad = (int) (16 * dp);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        col.addView(title("Lily's chat model", 22));
        col.addView(text("Chat runs entirely on this phone with a GGUF model, offline. Download one once: "
                + "it's a plain anonymous download from Hugging Face (no account, nothing about you is sent), "
                + "and nothing you say to her ever leaves the phone."));
        long ram = LocalLlm.totalRam(this);
        ModelDownload.Model rec = recommended(ram);
        col.addView(text(String.format(Locale.US, "This phone has %.1f GB of RAM: %s is the pick.",
                ram / 1e9, rec.name)));
        current = text("");
        col.addView(current);
        boolean net = canDownload();
        if (!net) col.addView(text("This build has no download permission: copy a .gguf onto the phone "
                + "and use \"Pick a GGUF I already have\"."));
        status = new TextView[models.length];
        main = new Button[models.length];
        delete = new Button[models.length];
        bars = new ProgressBar[models.length];
        for (int i = 0; i < models.length; i++) {
            ModelDownload.Model m = models[i];
            col.addView(title(m.name + (m == rec ? "  (recommended)" : ""), 17));
            col.addView(text(String.format(Locale.US, "%.2f GB download; %s.", m.size / 1e9, m.note)));
            status[i] = text("");
            col.addView(status[i]);
            bars[i] = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
            bars[i].setMax(1000);
            col.addView(bars[i]);
            LinearLayout row = new LinearLayout(this);
            final int k = i;
            main[i] = button("", v -> onMain(k));
            main[i].setEnabled(net);
            delete[i] = button("Delete", v -> confirmDelete(k));
            row.addView(main[i]);
            row.addView(delete[i]);
            col.addView(row);
        }
        col.addView(title("Model file", 17));
        col.addView(text("Her persona and settings (temperature, top_p, top_k, repeat penalty, context, "
                + "threads, max tokens), used with whichever model is active."));
        col.addView(button("Edit model file…", v -> startActivity(new Intent(this, ModelfileActivity.class))));
        col.addView(title("Already have one?", 17));
        col.addView(button("Pick a GGUF I already have…", v -> startActivity(
                new Intent(this, SetupActivity.class).putExtra(SetupActivity.EXTRA_PICK_MODEL, true))));
        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
    }

    @Override
    protected void onResume() {
        super.onResume();
        refresh();
        if (ModelService.running || ModelService.pending) ui.postDelayed(poll, 500);
    }

    @Override
    protected void onPause() {
        ui.removeCallbacks(poll);
        super.onPause();
    }

    static ModelDownload.Model recommended(long totalRam) {
        // "8 GB" phones report ~7.2-7.7 GB total (the kernel keeps some): count them as 8 GB.
        return totalRam >= (13L << 29) ? ModelDownload.ABLITERATED : ModelDownload.SMALL;
    }

    private boolean canDownload() {
        return checkSelfPermission(Manifest.permission.INTERNET) == PackageManager.PERMISSION_GRANTED;
    }

    private void onMain(int i) {
        ModelDownload.Model m = models[i];
        File dir = ModelDownload.dir(this);
        boolean mine = m.id.equals(ModelService.modelId);
        if (ModelDownload.installed(dir, m)) {
            use(m);
            return;
        }
        if ((ModelService.running || ModelService.pending) && mine) {
            ModelService.pause(this);
            ui.postDelayed(this::refresh, 300);
            return;
        }
        if (ModelService.running || ModelService.pending) return; // one download at a time
        if (LlmConfig.tooBig(m.size, LocalLlm.totalRam(this))) {
            new AlertDialog.Builder(this)
                    .setTitle("Probably too big for this phone")
                    .setMessage(m.name + " needs more RAM than this phone has, so it would likely fail to load. "
                            + "The 3B is the one for this phone. Download anyway?")
                    .setPositiveButton("Download anyway", (d, w) -> startDownload(m))
                    .setNegativeButton("Cancel", null)
                    .show();
            return;
        }
        startDownload(m);
    }

    private void startDownload(ModelDownload.Model m) {
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                && !Prefs.get(this).getBoolean("notify_asked_for_model", false)) {
            Prefs.get(this).edit().putBoolean("notify_asked_for_model", true).apply();
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIFY);
            // the download starts anyway; the permission only shows its progress notification
        }
        if (onMobileData() && !Prefs.get(this).getBoolean(Prefs.KEY_MODEL_MOBILE_OK, false)) {
            new AlertDialog.Builder(this)
                    .setTitle("Download over mobile data?")
                    .setMessage(String.format(Locale.US, "%s is %.1f GB. Download it over mobile data, or wait "
                            + "for Wi-Fi?", m.name, m.size / 1e9))
                    .setPositiveButton("Use mobile data", (d, w) -> {
                        Prefs.get(this).edit().putBoolean(Prefs.KEY_MODEL_MOBILE_OK, true).apply();
                        go(m);
                    })
                    .setNegativeButton("Wait for Wi-Fi", (d, w) -> status(m).setText(
                            "Waiting for Wi-Fi. Tap Download when you're on it."))
                    .show();
            return;
        }
        go(m);
    }

    private void go(ModelDownload.Model m) {
        ModelService.start(this, m);
        refresh();
        ui.removeCallbacks(poll);
        ui.postDelayed(poll, 300);
        // while it downloads: the editable model file pops up (Save keeps it for this model)
        startActivity(new Intent(this, ModelfileActivity.class).putExtra(ModelfileActivity.EXTRA_FROM, m.file));
    }

    private TextView status(ModelDownload.Model m) {
        for (int i = 0; i < models.length; i++) if (models[i] == m) return status[i];
        return current;
    }

    private void use(ModelDownload.Model m) {
        File f = ModelDownload.file(ModelDownload.dir(this), m);
        Prefs.get(this).edit().putString(Prefs.KEY_MODEL, f.getAbsolutePath())
                .remove(Prefs.KEY_MODEL_LOADING).apply();
        refresh();
    }

    private void confirmDelete(int i) {
        ModelDownload.Model m = models[i];
        if (m.id.equals(ModelService.modelId) && (ModelService.running || ModelService.pending)) return;
        new AlertDialog.Builder(this)
                .setTitle("Delete " + m.name + "?")
                .setMessage("Frees " + String.format(Locale.US, "%.1f GB", ModelDownload.have(
                        ModelDownload.dir(this), m) / 1e9) + ". You can download it again later.")
                .setPositiveButton("Delete", (d, w) -> {
                    File dir = ModelDownload.dir(this);
                    File f = ModelDownload.file(dir, m);
                    String cur = Prefs.modelPath(this);
                    if (f.getAbsolutePath().equals(cur)) Prefs.get(this).edit().remove(Prefs.KEY_MODEL).apply();
                    //noinspection ResultOfMethodCallIgnored
                    f.delete();
                    //noinspection ResultOfMethodCallIgnored
                    ModelDownload.part(dir, m).delete();
                    refresh();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void refresh() {
        File dir = ModelDownload.dir(this);
        String cur = Prefs.modelPath(this);
        boolean curOk = cur != null && new File(cur).isFile();
        current.setText(curOk ? "Chat uses: " + new File(cur).getName() : "Chat has no model yet.");
        boolean busy = ModelService.running || ModelService.pending;
        for (int i = 0; i < models.length; i++) {
            ModelDownload.Model m = models[i];
            boolean mine = m.id.equals(ModelService.modelId);
            boolean installed = ModelDownload.installed(dir, m);
            long have = ModelDownload.have(dir, m);
            boolean inUse = installed && curOk && ModelDownload.file(dir, m).getAbsolutePath().equals(cur);
            String st;
            if (busy && mine) {
                long d = ModelService.done, t = ModelService.total > 0 ? ModelService.total : m.size;
                st = ModelService.status + String.format(Locale.US, " (%d / %d MB)", d >> 20, t >> 20);
                bars[i].setProgress((int) Math.min(1000, d * 1000 / Math.max(1, t)));
                main[i].setText("Pause");
            } else if (installed) {
                st = inUse ? "✓ Downloaded, checked, and in use." : "✓ Downloaded and checked.";
                bars[i].setProgress(1000);
                main[i].setText(inUse ? "✓ In use" : "Use this one");
            } else {
                String last = mine && ModelService.error != null ? ModelService.status + " " : "";
                st = last + (have > 0 ? String.format(Locale.US, "%d of %d MB kept; resumes from there.",
                        have >> 20, m.size >> 20) : "Not downloaded.");
                bars[i].setProgress((int) (have * 1000 / m.size));
                main[i].setText(have > 0 ? "Resume download" : "Download");
            }
            status[i].setText(st);
            boolean net = canDownload();
            main[i].setEnabled(installed ? !inUse : net && (!busy || mine));
            delete[i].setVisibility(have > 0 ? View.VISIBLE : View.GONE);
            delete[i].setEnabled(!(busy && mine));
        }
    }

    /** True on a metered network (mobile data); false on Wi-Fi or when it can't tell. */
    private boolean onMobileData() {
        try {
            android.net.ConnectivityManager cm = getSystemService(android.net.ConnectivityManager.class);
            return cm != null && cm.getActiveNetwork() != null && cm.isActiveNetworkMetered();
        } catch (RuntimeException e) {
            return false;
        }
    }

    private TextView title(String s, int sp) {
        TextView t = text(s);
        t.setTextSize(sp);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, (int) (14 * getResources().getDisplayMetrics().density), 0, 4);
        return t;
    }

    private TextView text(String s) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(15);
        return t;
    }

    private Button button(String s, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setOnClickListener(l);
        return b;
    }
}
