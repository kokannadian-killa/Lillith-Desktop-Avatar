package com.kokannadian.lillith.qsec;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.io.IOException;
import java.util.List;

/**
 * QuantumSec on Android: scan for root / system-invasion signs and risky
 * grants, explain each in plain words, and offer fixes. Settings links only
 * open the right screen (you make the change there). Root fixes appear only
 * on a rooted phone and run only after you tap Run on a dialog showing the
 * exact command; each keeps a backup and an audit line. The first scan's
 * baseline trusts the device as it is now. No network.
 */
public final class SecurityActivity extends Activity {
    private LinearLayout list;
    private File dir;
    private boolean rooted;
    private RootRemedy root;
    private final Handler ui = new Handler(Looper.getMainLooper());

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        setTitle("QuantumSec · Security");
        dir = new File(getFilesDir(), ".biotek/quantumsec/host-defense");
        root = new RootRemedy(dir, new RootRemedy.SuRunner());
        ScrollView sv = new ScrollView(this);
        list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        int pad = (int) (12 * getResources().getDisplayMetrics().density);
        list.setPadding(pad, pad, pad, pad);
        sv.addView(list);
        setContentView(sv);
        scan(false);
    }

    private void header(String status) {
        list.removeAllViews();
        TextView t = new TextView(this);
        t.setText("Local scan only — nothing leaves this phone.\n" + status);
        list.addView(t);
        LinearLayout row = new LinearLayout(this);
        Button scan = new Button(this);
        scan.setText("Scan now");
        scan.setOnClickListener(v -> scan(false));
        Button rebase = new Button(this);
        rebase.setText("Reset baseline");
        rebase.setOnClickListener(v -> new AlertDialog.Builder(this)
                .setTitle("Reset baseline?")
                .setMessage("Everything installed and granted right now becomes \"normal\". Only do this after reviewing the findings.")
                .setPositiveButton("Reset", (d, w) -> scan(true))
                .setNegativeButton("Cancel", null).show());
        row.addView(scan);
        row.addView(rebase);
        RootRemedy.Plan undo = root.planUndoLast();
        if (undo != null) {
            Button u = new Button(this);
            u.setText("Undo last root fix");
            u.setOnClickListener(v -> confirmRoot(undo));
            row.addView(u);
        }
        list.addView(row);
    }

    private void scan(boolean rebaseline) {
        header("Scanning…");
        new Thread(() -> {
            try {
                DeviceFacts f = new AndroidFacts(this);
                File bf = new File(dir, "baseline.properties");
                Baseline base = rebaseline ? null : Baseline.load(bf);
                boolean first = base == null;
                List<Finding> found = Detector.scan(f, base);
                if (first) {
                    try {
                        Baseline.capture(f, System.currentTimeMillis()).save(bf);
                    } catch (IOException ignored) {
                        // shown as "baseline not saved" below
                    }
                }
                boolean r = Detector.rooted(f);
                ui.post(() -> show(found, first, r, bf.isFile()));
            } catch (Throwable e) {
                // an odd device (null package info, a dead system service) must not take the whole app down
                String m = String.valueOf(e);
                ui.post(() -> {
                    header("The scan could not finish: " + m);
                });
            }
        }, "qsec-scan").start();
    }

    private static int color(Severity s) {
        switch (s) {
            case CRITICAL: return Color.rgb(220, 20, 60);
            case HIGH: return Color.rgb(255, 120, 40);
            case MEDIUM: return Color.rgb(230, 190, 40);
            default: return Color.GRAY;
        }
    }

    private void show(List<Finding> found, boolean first, boolean r, boolean saved) {
        rooted = r;
        header((first ? (saved ? "Baseline created now. " : "Baseline not saved. ") : "")
                + (rooted ? "Root detected: root fixes are offered (each asks first). " : "")
                + found.size() + " finding(s).");
        if (first) {
            TextView note = new TextView(this);
            note.setText("The first scan's baseline trusts the device as it is now: whatever is already installed and granted is treated as the starting point, not as a new change. Review these findings carefully. Use Reset baseline only after you have removed anything you do not want kept as normal.");
            list.addView(note);
        }
        for (Finding f : found) {
            TextView t = new TextView(this);
            t.setText("[" + f.severity + "] " + f.title);
            t.setTextColor(color(f.severity));
            t.setTextSize(16);
            list.addView(t);
            TextView e = new TextView(this);
            e.setText(f.explain);
            list.addView(e);
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.VERTICAL);
            for (Fix x : f.fixes) {
                Button btn = new Button(this);
                btn.setText(x.label);
                btn.setOnClickListener(v -> {
                    if (x.kind == Fix.Kind.DEEP_LINK) open(x);
                    else {
                        try {
                            confirmRoot(RootRemedy.plan(x));
                        } catch (RootRemedy.RemedyException ex) {
                            toast(ex.getMessage());
                        }
                    }
                });
                row.addView(btn);
            }
            list.addView(row);
        }
    }

    private void open(Fix x) {
        Intent i = new Intent(x.action);
        if (x.data != null) i.setData(Uri.parse(x.data));
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            startActivity(i);
        } catch (ActivityNotFoundException | SecurityException e) {
            startActivity(new Intent(Settings.ACTION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }

    private void confirmRoot(RootRemedy.Plan p) {
        new AlertDialog.Builder(this)
                .setTitle("BLOOD SEAL · " + p.label)
                .setMessage(p.dialogText())
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Run", (d, w) -> {
                    RootRemedy.ConfirmToken tok = RootRemedy.ConfirmToken.fromTap(p);
                    new Thread(() -> {
                        String msg;
                        try {
                            String out = root.apply(p, tok, rooted);
                            msg = "Done. " + (out.isEmpty() ? "" : out);
                        } catch (RootRemedy.RemedyException ex) {
                            msg = ex.getMessage();
                        } catch (RuntimeException ex) {
                            msg = "could not run: " + ex;
                        }
                        String m = msg;
                        ui.post(() -> {
                            toast(m);
                            scan(false);
                        });
                    }, "qsec-root-fix").start();
                })
                .show();
    }

    private void toast(String m) {
        new AlertDialog.Builder(this).setMessage(m).setPositiveButton("OK", null).show();
    }
}
