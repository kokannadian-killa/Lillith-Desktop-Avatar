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
import android.app.KeyguardManager;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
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
    }

    /** PR19-1: rescan whenever you come back (e.g. from a Settings link), so fixes never act on a stale scan. */
    @Override
    protected void onResume() {
        super.onResume();
        scan(false);
    }

    // FLAG_WINDOW_IS_OBSCURED (API 9) and FLAG_WINDOW_IS_PARTIALLY_OBSCURED (API 29) as literals (minSdk 26)
    static final int OBSCURED_FLAGS = 0x1 | 0x2;
    /** A real tap must be followed by its click within this window. */
    static final long REAL_TAP_MS = 1500;

    /** PR19-2: a finger/stylus on a touchscreen, with no window on top of ours. */
    static boolean isRealTouch(MotionEvent ev) {
        if ((ev.getFlags() & OBSCURED_FLAGS) != 0) return false;
        if (!ev.isFromSource(InputDevice.SOURCE_TOUCHSCREEN)) return false;
        int tool = ev.getToolType(0);
        return tool == MotionEvent.TOOL_TYPE_FINGER || tool == MotionEvent.TOOL_TYPE_STYLUS;
    }

    /**
     * PR19-2: {@code action} runs only for a real finger tap. Accessibility
     * ACTION_CLICK, keyboard/D-pad Enter and performClick() with no real touch
     * just before are refused; touches through an overlay are filtered.
     */
    private void realTapOnly(Button b, Runnable action) {
        b.setFilterTouchesWhenObscured(true);
        final long[] lastTouch = {0};
        b.setOnTouchListener((v, ev) -> {
            if (ev.getActionMasked() == MotionEvent.ACTION_DOWN || ev.getActionMasked() == MotionEvent.ACTION_UP) {
                if (isRealTouch(ev)) {
                    if (ev.getActionMasked() == MotionEvent.ACTION_UP) lastTouch[0] = SystemClock.uptimeMillis();
                } else {
                    lastTouch[0] = 0;
                    return true; // swallow: no click from an obscured or non-touchscreen event
                }
            }
            return false;
        });
        b.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override
            public boolean performAccessibilityAction(View host, int act, Bundle args) {
                if (act == AccessibilityNodeInfo.ACTION_CLICK || act == AccessibilityNodeInfo.ACTION_LONG_CLICK) return false;
                return super.performAccessibilityAction(host, act, args);
            }
        });
        b.setOnClickListener(v -> {
            long t = lastTouch[0];
            lastTouch[0] = 0;
            if (t == 0 || SystemClock.uptimeMillis() - t > REAL_TAP_MS) {
                toast("Root actions need a real finger tap on the screen.");
                return;
            }
            action.run();
        });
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
            realTapOnly(u, () -> {
                String warn = RootRemedy.downgradeWarning(undo.command);
                if (warn == null) {
                    confirmRoot(undo);
                } else {
                    // PR19-3: say clearly that this undo lowers security before the Run dialog
                    new AlertDialog.Builder(this)
                            .setTitle("This undo lowers security")
                            .setMessage(warn + "\n\nOnly continue if you are sure.")
                            .setNegativeButton("Cancel", null)
                            .setPositiveButton("Continue", (d, w) -> confirmRoot(undo))
                            .show();
                }
            });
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
        AlertDialog dlg = new AlertDialog.Builder(this)
                .setTitle("BLOOD SEAL · " + p.label)
                .setMessage(p.dialogText())
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Run", null)
                .create();
        dlg.show();
        // PR19-2: a real finger tap on Run, then PR19-7: your screen-lock credential
        realTapOnly(dlg.getButton(AlertDialog.BUTTON_POSITIVE), () -> {
            dlg.dismiss();
            requireCredential(p);
        });
    }

    static final int REQ_CONFIRM_CREDENTIAL = 0x51C;
    /** The plan waiting for the API 26-29 confirm-credential screen to return. */
    private RootRemedy.Plan pendingCredentialPlan;

    /**
     * PR19-7: an accessibility app can inject a finger tap (dispatchGesture),
     * but it cannot enter your PIN/pattern/password or pass a strong biometric.
     * So no root action (fix or undo) gets a token until the device credential
     * is confirmed. With no secure lock screen, root actions are refused.
     */
    private void requireCredential(RootRemedy.Plan p) {
        KeyguardManager km = (KeyguardManager) getSystemService(KEYGUARD_SERVICE);
        String refusal = RootRemedy.lockScreenRefusal(km != null && km.isDeviceSecure());
        if (refusal != null) {
            toast(refusal);
            return;
        }
        if (Build.VERSION.SDK_INT >= 30) {
            BiometricPrompt prompt = new BiometricPrompt.Builder(this)
                    .setTitle("Confirm root action")
                    .setDescription(p.label)
                    .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG
                            | BiometricManager.Authenticators.DEVICE_CREDENTIAL)
                    .build();
            prompt.authenticate(new CancellationSignal(), getMainExecutor(),
                    new BiometricPrompt.AuthenticationCallback() {
                        @Override
                        public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult r) {
                            onCredentialConfirmed(p);
                        }

                        @Override
                        public void onAuthenticationError(int code, CharSequence msg) {
                            toast("Not confirmed, nothing was run: " + msg);
                        }
                    });
        } else {
            Intent i = km.createConfirmDeviceCredentialIntent("Confirm root action", p.label);
            if (i == null) {
                toast(RootRemedy.lockScreenRefusal(false));
                return;
            }
            pendingCredentialPlan = p;
            startActivityForResult(i, REQ_CONFIRM_CREDENTIAL);
        }
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req != REQ_CONFIRM_CREDENTIAL) return;
        RootRemedy.Plan p = pendingCredentialPlan;
        pendingCredentialPlan = null;
        if (p == null) return;
        if (res == RESULT_OK) {
            onCredentialConfirmed(p);
        } else {
            toast("Not confirmed, nothing was run.");
        }
    }

    /** PR19-7: the ONLY place a consent token is minted; called only from the two auth-success paths. */
    private void onCredentialConfirmed(RootRemedy.Plan p) {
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
    }

    private void toast(String m) {
        new AlertDialog.Builder(this).setMessage(m).setPositiveButton("OK", null).show();
    }
}
