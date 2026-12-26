package com.kokannadian.lillith;

import android.Manifest;
import android.app.Activity;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.drawable.Icon;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.view.View;
import android.widget.Button;
import android.widget.HorizontalScrollView;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * First-run setup: overlay permission, notifications, the local GGUF model
 * (side-loaded by the user, copied into app storage; nothing is downloaded),
 * her size, the one-time clip-pack download (only when this APK carries part
 * of her clips; it starts by itself on first launch in {@link ClipPackService},
 * see {@link ClipPack}), then start/hide the overlay. Also offers a pinned home-screen
 * shortcut (once, after her first start; plus a button) where the launcher
 * supports it, and the launcher-icon picker (one activity-alias per icon in
 * the manifest; picking enables that alias and disables the others).
 */
public final class SetupActivity extends Activity {
    private static final int REQ_PICK_MODEL = 10;
    /** Intent extra: open the GGUF file picker straight away (from {@link ModelActivity}). */
    static final String EXTRA_PICK_MODEL = "pick_model";
    private static final int REQ_NOTIFY = 11;
    /** Ko's phone pick (S23 Ultra): uncensored Dolphin, Q4_0 (fastest quant on ARM). */
    static final String PHONE_MODEL_FILE = "dolphin3.0-llama3.1-8b-q4_0.gguf";
    static final String PHONE_MODEL_NAME = "Dolphin 3.0 Llama 3.1 8B Q4_0";
    /** Name keywords of uncensored fine-tunes (lillith-setup UNCENSORED_KEYWORDS). */
    private static final String[] UNCENSORED = {"dolphin", "uncensored", "abliterated", "hermes", "nous"};

    private TextView overlayStatus, notifyStatus, modelStatus, sizeLabel, startStatus;
    private Button overlayBtn, notifyBtn, pickBtn, removeBtn, startBtn;
    private ProgressBar progress;
    private TextView iconStatus;
    private ImageButton[] iconBtns;
    private boolean busy;
    /**
     * A GGUF import is copying (process-wide, so a recreated window can't start
     * a second one; the copy finishes and is saved even if setup is closed).
     */
    private static volatile boolean importing;
    private TextView packStatus;
    private Button packBtn, packCancel;
    /** Ko paused the clip download in this process: don't auto-start it again until he taps Download. */
    private static boolean packPaused;
    /** The mobile-data question was shown in this process. */
    private static boolean mobileAsked;
    private static final String KEY_NOTIFY_ASKED = "notify_asked_for_clips";
    private static final String KEY_MOBILE_OK = "clips_mobile_data_ok";
    private final android.os.Handler ui = new android.os.Handler(android.os.Looper.getMainLooper());
    private final Runnable packPoll = new Runnable() {
        @Override
        public void run() {
            safeRefresh();
            if (ClipPackService.running || ClipPackService.pending) ui.postDelayed(this, 500);
        }
    };
    private TextView pillOverlay, pillModel, pillClips;
    private Button quickToggle;
    private TextView crashStatus;
    private Button crashShare;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        float dp = getResources().getDisplayMetrics().density;
        int pad = (int) (16 * dp);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);

        // Branded header: live status pills + quick action bar (same hub look as the desktop settings).
        LinearLayout pills = new LinearLayout(this);
        pills.setOrientation(LinearLayout.VERTICAL);
        pills.setGravity(android.view.Gravity.END);
        pillOverlay = Ui.pill(this, "", Ui.TEXT_MUTE);
        pillModel = Ui.pill(this, "", Ui.TEXT_MUTE);
        pillClips = Ui.pill(this, "", Ui.TEXT_MUTE);
        pills.addView(pillOverlay);
        for (TextView p : new TextView[]{pillModel, pillClips}) {
            LinearLayout.LayoutParams pl = new LinearLayout.LayoutParams(
                    android.view.ViewGroup.LayoutParams.WRAP_CONTENT, android.view.ViewGroup.LayoutParams.WRAP_CONTENT);
            pl.topMargin = (int) (4 * dp);
            pills.addView(p, pl);
        }
        col.addView(Ui.header(this, "Lillith", "Your desktop demon, now on your phone", pills));
        quickToggle = new Button(this);
        Ui.primary(quickToggle, false);
        quickToggle.setOnClickListener(v -> toggle());
        Button quickChat = new Button(this);
        quickChat.setText("Chat");
        Ui.ghost(quickChat);
        quickChat.setOnClickListener(v -> startActivity(new Intent(this, ChatActivity.class)));
        Button quickPose = new Button(this);
        quickPose.setText("Pose");
        Ui.ghost(quickPose);
        quickPose.setOnClickListener(v -> showClipPicker());
        col.addView(Ui.actionBar(this, quickToggle, quickChat, quickPose));

        col.addView(title("1. Float over other apps", 18));
        overlayStatus = text("");
        col.addView(overlayStatus);
        overlayBtn = button("Allow 'display over other apps'", v -> startActivity(new Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:" + getPackageName()))));
        col.addView(overlayBtn);

        col.addView(title("2. Notification", 18));
        notifyStatus = text("");
        col.addView(notifyStatus);
        notifyBtn = button("Allow notification", v -> {
            if (Build.VERSION.SDK_INT >= 33) {
                requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIFY);
            }
        });
        col.addView(notifyBtn);

        col.addView(title("3. Local chat model", 18));
        col.addView(text("Lily chats with a GGUF model that runs with llama.cpp right here on the phone, "
                + "fully offline: nothing you say leaves the phone. Tap Download a model to get "
                + ModelDownload.ABLITERATED.name + " (4.9 GB, recommended on phones with 8 GB+ RAM such as "
                + "the S23 Ultra), the standard Dolphin 8B, or the 3B (2.0 GB, any phone); it only downloads "
                + "when you tap, and you can edit her model file while it downloads. "
                + "Or pick a .gguf you already copied onto the phone."));
        modelStatus = text("");
        col.addView(modelStatus);
        col.addView(button("Download a model…", v -> startActivity(new Intent(this, ModelActivity.class))));
        pickBtn = button("Pick GGUF file…", v -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            i.setType("*/*");
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
            try {
                startActivityForResult(i, REQ_PICK_MODEL);
            } catch (Throwable e) {
                CrashLog.showError(this, "No file picker", CrashLog.caught(this, "pick model", e));
            }
        });
        col.addView(pickBtn);
        removeBtn = button("Remove model", v -> {
            String p = Prefs.modelPath(this);
            if (p != null) //noinspection ResultOfMethodCallIgnored
                new File(p).delete();
            Prefs.get(this).edit().remove(Prefs.KEY_MODEL).apply();
            refresh();
        });
        col.addView(removeBtn);

        col.addView(title("4. Size", 18));
        sizeLabel = text("");
        col.addView(sizeLabel);
        SeekBar size = new SeekBar(this);
        size.setMax(150); // 50% .. 200%
        size.setProgress(Math.round(Prefs.size(this) * 100) - 50);
        size.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar s, int p, boolean user) {
                Prefs.get(SetupActivity.this).edit().putFloat(Prefs.KEY_SIZE, (p + 50) / 100f).apply();
                refresh();
            }

            @Override
            public void onStartTrackingTouch(SeekBar s) {}

            @Override
            public void onStopTrackingTouch(SeekBar s) {}
        });
        col.addView(size);

        col.addView(title("5. Icon", 18));
        iconStatus = text("");
        col.addView(iconStatus);
        col.addView(iconPicker(dp));

        col.addView(title("Pick a clip", 18));
        pickStatus = text("");
        col.addView(pickStatus);
        col.addView(button("Choose her clip...", v -> showClipPicker()));
        updatePickStatus();

        col.addView(title("Outfit", 18));
        outfitStatus = text("");
        col.addView(outfitStatus);
        col.addView(button("Choose her outfit...", v -> OutfitPicker.show(this, this::updateOutfitStatus)));
        updateOutfitStatus();

        col.addView(title("Voice", 18));
        voiceStatus = text("");
        col.addView(voiceStatus);
        col.addView(button("Choose her voice...", v -> VoicePicker.show(this, this::updateVoiceStatus)));
        updateVoiceStatus();

        col.addView(title("Offline & Entitlements", 18));
        col.addView(text("Local-only mode, the local model endpoint and offline bots. Nothing here uses the internet."));
        col.addView(button("Offline & Entitlements...", v -> startActivity(new Intent(this, OfflineActivity.class))));
        col.addView(button("Swarm...", v -> startActivity(new Intent(this, com.kokannadian.lillith.swarm.SwarmActivity.class))));
        col.addView(button("Device access (files, apps, Termux)...", v -> startActivity(new Intent(this, DeviceAccessActivity.class))));

        android.widget.CheckBox tapThrough = new android.widget.CheckBox(this);
        tapThrough.setText("Let taps through while typing or chatting");
        tapThrough.setChecked(TapThrough.enabled(this));
        tapThrough.setOnCheckedChangeListener((v, on) -> Prefs.get(this).edit().putBoolean(Prefs.KEY_TAP_THROUGH, on).apply());
        col.addView(tapThrough);

        col.addView(title("What she knows", 18));
        col.addView(button("What she knows (Lily's memory)...", v -> startActivity(new Intent(this, MemoryActivity.class))));

        ClipPack.Info pack = ClipPack.info(this);
        if (pack != null) {
            col.addView(title("6. The rest of her clips (downloads by itself)", 18));
            String how = pack.pieces > 0
                    ? (pack.size / 1_000_000 + " MB in " + pack.pieces + " ~50 MB pieces")
                    : (pack.size / 1_000_000 + " MB");
            col.addView(text(pack.clips + " of her " + pack.totalClips + " clips didn't fit inside the app, "
                    + "so they download by themselves the first time you open Lillith (" + how
                    + ") from the public GitHub release " + pack.tag + ". No sign-in needed. "
                    + "It keeps going with the screen off, picks up where it stopped if the connection "
                    + "drops, and checks every piece. Wi-Fi recommended. She starts with all her clips "
                    + "when it's done, and works with the clips she has meanwhile."));
            packStatus = text("");
            col.addView(packStatus);
            packBtn = button("Download her clips", v -> {
                packPaused = false;
                ClipPackService.error = null;
                ClipPackService.fatal = false;
                // an explicit tap is consent to use whatever network is up
                Prefs.get(this).edit().putBoolean(KEY_MOBILE_OK, true).apply();
                ClipPackService.start(this);
                startPackPoll();
            });
            col.addView(packBtn);
            packCancel = button("Pause download", v -> {
                packPaused = true;
                ClipPackService.pause(this);
            });
            packCancel.setVisibility(View.GONE);
            col.addView(packCancel);
        }

        int go = SystemStatusSettings.addSection(this, col, pack != null ? 7 : 6);
        col.addView(title(go + ". Go", 18));
        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setVisibility(View.GONE);
        col.addView(progress);
        startStatus = text("");
        col.addView(startStatus);
        startBtn = button("Start Lillith", v -> toggle());
        col.addView(startBtn);
        col.addView(button("Chat with Lily", v -> startActivity(new Intent(this, ChatActivity.class))));
        if (canPinShortcut()) {
            col.addView(button("Add Lillith to the home screen", v -> requestPinShortcut()));
        }

        col.addView(title("Problems?", 18));
        crashStatus = text("");
        col.addView(crashStatus);
        crashShare = button("Share crash log", v -> CrashLog.share(this));
        col.addView(crashShare);

        Ui.cardify(col);
        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
        if (b == null && getIntent() != null && getIntent().getBooleanExtra(EXTRA_PICK_MODEL, false)) {
            pickBtn.post(pickBtn::performClick);
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        // singleTask: "Pick a GGUF I already have" from the model screen lands here
        if (intent != null && intent.getBooleanExtra(EXTRA_PICK_MODEL, false) && pickBtn != null) {
            pickBtn.post(pickBtn::performClick);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        maybeAutoStartPack();
        startPackPoll();
        refresh();
    }

    /**
     * First launch (and every launch until it's done): fetch the clip pack by
     * itself. Asks for the notification permission first on Android 13+ (so the
     * progress notification and its Pause button show), and asks once before
     * using mobile data. Never auto-retries a fatal failure (no space, release
     * changed) or a download Ko paused.
     */
    private void maybeAutoStartPack() {
        if (packStatus == null || packPaused || ClipPackService.fatal || ClipPackService.running
                || ClipPackService.pending || ClipPack.installed(this)) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                && !Prefs.get(this).getBoolean(KEY_NOTIFY_ASKED, false)) {
            Prefs.get(this).edit().putBoolean(KEY_NOTIFY_ASKED, true).apply();
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIFY);
            return; // onRequestPermissionsResult starts it
        }
        if (onMobileData() && !Prefs.get(this).getBoolean(KEY_MOBILE_OK, false)) {
            if (mobileAsked) return;
            mobileAsked = true;
            ClipPack.Info pack = ClipPack.info(this);
            long mb = pack == null ? 0 : pack.size / 1_000_000;
            new android.app.AlertDialog.Builder(this)
                    .setTitle("Download her clips over mobile data?")
                    .setMessage("You're not on Wi-Fi. Her clips are about " + mb + " MB. Download them now "
                            + "over mobile data, or wait until you're on Wi-Fi (they start by themselves the "
                            + "next time you open Lillith on Wi-Fi).")
                    .setPositiveButton("Download now", (d, w) -> {
                        Prefs.get(this).edit().putBoolean(KEY_MOBILE_OK, true).apply();
                        ClipPackService.start(this);
                        startPackPoll();
                    })
                    .setNegativeButton("Wait for Wi-Fi", (d, w) -> {
                        packPaused = true;
                        ClipPackService.status = "Waiting for Wi-Fi. Tap Download to use mobile data instead.";
                        ClipPackService.error = "waiting for Wi-Fi";
                        safeRefresh();
                    })
                    .setCancelable(false)
                    .show();
            return;
        }
        ClipPackService.start(this);
    }

    /** True on a metered network (mobile data); false on Wi-Fi or when it can't tell. */
    private boolean onMobileData() {
        try {
            android.net.ConnectivityManager cm = getSystemService(android.net.ConnectivityManager.class);
            return cm != null && cm.getActiveNetwork() != null && cm.isActiveNetworkMetered();
        } catch (RuntimeException e) {
            return false; // no ACCESS_NETWORK_STATE (full APK) or no answer
        }
    }

    @Override
    protected void onPause() {
        ui.removeCallbacks(packPoll);
        super.onPause();
    }

    private void startPackPoll() {
        ui.removeCallbacks(packPoll);
        ui.postDelayed(packPoll, 300);
    }

    private void refresh() {
        boolean overlay = Settings.canDrawOverlays(this);
        overlayStatus.setText(overlay ? "✓ Allowed" : "Needed so she can sit on top of your apps.");
        overlayBtn.setEnabled(!overlay);
        boolean notify = Build.VERSION.SDK_INT < 33
                || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
        notifyStatus.setText(notify ? "✓ Allowed" : "Android shows a small 'Lillith is on screen' notification while she's out.");
        notifyBtn.setEnabled(!notify);
        String model = Prefs.modelPath(this);
        boolean hasModel = model != null && new File(model).isFile();
        modelStatus.setText(hasModel ? "✓ " + new File(model).getName()
                + String.format(" (%.1f GB)", new File(model).length() / 1e9)
                + (isUncensored(new File(model).getName()) ? ""
                    : ". Heads-up: that looks like a stock (censored) model, which may refuse or "
                    + "soften Lily. " + PHONE_MODEL_NAME + " is the pick.")
                : "No model yet: she'll still play, just no chat.");
        removeBtn.setEnabled(hasModel && !busy && !importing);
        pickBtn.setEnabled(!busy && !importing);
        if (importing && !busy) modelStatus.setText("Still copying the model in the background…");
        sizeLabel.setText(String.format("%d%% of the desktop default size", Math.round(Prefs.size(this) * 100)));
        String icon = Prefs.icon(this);
        iconStatus.setText("Launcher icon: " + iconName(icon)
                + ". Tap one to switch (the home screen may reload for a moment).");
        for (int i = 0; i < iconBtns.length; i++) {
            boolean on = IconSet.IDS[i].equals(icon);
            iconBtns[i].setAlpha(on ? 1f : 0.55f);
            iconBtns[i].setSelected(on);
            iconBtns[i].setBackgroundColor(on ? 0xFFC4001A : 0x00000000);
        }
        if (packStatus != null) {
            boolean dl = ClipPackService.running || ClipPackService.pending;
            boolean have = !dl && ClipPack.installed(this);
            String st = ClipPackService.status;
            long d = ClipPackService.done, t = ClipPackService.total;
            if (dl) {
                packStatus.setText(t > 1000
                        ? String.format(java.util.Locale.US, "%s %d / %d MB", st, d / 1_000_000, t / 1_000_000)
                        : st);
            } else if (have) {
                packStatus.setText("✓ All her clips are installed");
            } else if (ClipPackService.error != null) {
                packStatus.setText(st);
            } else {
                packStatus.setText("Not downloaded yet.");
            }
            packBtn.setText(ClipPackService.error != null ? "Retry download" : "Download her clips");
            packBtn.setVisibility(have || dl ? View.GONE : View.VISIBLE);
            packCancel.setVisibility(dl ? View.VISIBLE : View.GONE);
            if (!busy) {
                if (dl) {
                    progress.setVisibility(View.VISIBLE);
                    progress.setMax(1000);
                    progress.setIndeterminate(t <= 1);
                    if (t > 1) progress.setProgress((int) Math.min(1000, d * 1000 / t));
                } else {
                    progress.setIndeterminate(false);
                    progress.setVisibility(View.GONE);
                }
            }
        }
        boolean haveLog = CrashLog.exists(this);
        crashStatus.setText(!haveLog ? "No crashes logged."
                : CrashLog.hasNew(this) ? "Lillith hit a problem last time. Please share the crash log ("
                        + CrashLog.file(this).getAbsolutePath() + ")."
                : "Crash log: " + CrashLog.file(this).getAbsolutePath());
        crashShare.setEnabled(haveLog);
                startBtn.setText(OverlayService.running ? "Hide Lillith" : "Start Lillith");
        startBtn.setEnabled(overlay && !busy);
        updateHeader(overlay, hasModel);
    }

    /** Header pills + quick Start/Hide button mirror the live overlay / model / clip-pack state. */
    private void updateHeader(boolean overlayAllowed, boolean hasModel) {
        boolean on = OverlayService.running;
        Ui.setPill(pillOverlay, on ? "● Overlay running" : overlayAllowed ? "○ Overlay stopped" : "○ Overlay not allowed",
                on ? Ui.OK : overlayAllowed ? Ui.TEXT_MUTE : Ui.WARN);
        Ui.setPill(pillModel, hasModel ? "Local model ready" : "No local model", hasModel ? Ui.VIOLET : Ui.WARN);
        boolean dl = ClipPackService.running || ClipPackService.pending;
        ClipPack.Info pk = ClipPack.info(this);
        if (pk == null || ClipPack.installed(this)) Ui.setPill(pillClips, "Clips ready", Ui.PINK);
        else Ui.setPill(pillClips, dl ? "Clips downloading…" : "Clips pending", Ui.WARN);
        quickToggle.setText(on ? "Hide" : "Start");
        quickToggle.setEnabled(overlayAllowed && !busy);
        Ui.primary(quickToggle, on);
    }

    /** A row of the launcher icons ({@link IconSet}); a tap switches the icon. */
    private View iconPicker(float dp) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        iconBtns = new ImageButton[IconSet.IDS.length];
        int size = (int) (64 * dp), m = (int) (4 * dp);
        for (int i = 0; i < IconSet.IDS.length; i++) {
            final String id = IconSet.IDS[i];
            ImageButton b = new ImageButton(this);
            int res = iconRes(id);
            if (res != 0) b.setImageResource(res);
            b.setScaleType(ImageButton.ScaleType.FIT_CENTER);
            b.setPadding(m, m, m, m);
            b.setContentDescription(IconSet.NAMES[i]);
            b.setOnClickListener(v -> setIcon(id));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(size, size);
            lp.setMargins(m, m, m, m);
            row.addView(b, lp);
            iconBtns[i] = b;
        }
        HorizontalScrollView hs = new HorizontalScrollView(this);
        hs.addView(row);
        return hs;
    }

    private int iconRes(String id) {
        return getResources().getIdentifier(IconSet.mipmap(id), "mipmap", getPackageName());
    }

    private static String iconName(String id) {
        for (int i = 0; i < IconSet.IDS.length; i++) {
            if (IconSet.IDS[i].equals(id)) return IconSet.NAMES[i];
        }
        return id;
    }

    /**
     * Makes {@code id} the launcher icon: enables its activity-alias, then
     * disables the others (so there is always one launcher entry). The
     * launcher may refresh (briefly restart) to show it.
     */
    private void setIcon(String id) {
        if (id.equals(Prefs.icon(this))) return;
        PackageManager pm = getPackageManager();
        String pkg = SetupActivity.class.getPackage().getName();
        try {
            pm.setComponentEnabledSetting(new ComponentName(getPackageName(), IconSet.alias(pkg, id)),
                    PackageManager.COMPONENT_ENABLED_STATE_ENABLED, PackageManager.DONT_KILL_APP);
            for (String other : IconSet.IDS) {
                if (other.equals(id)) continue;
                pm.setComponentEnabledSetting(new ComponentName(getPackageName(), IconSet.alias(pkg, other)),
                        PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP);
            }
            Prefs.get(this).edit().putString(Prefs.KEY_ICON, id).apply();
        } catch (RuntimeException e) {
            iconStatus.setText("Could not switch the icon: " + e.getMessage());
            return;
        }
        refresh();
    }

    /** The launcher can pin shortcuts (ShortcutManager, API 26+, launcher-dependent). */
    private boolean canPinShortcut() {
        try {
            ShortcutManager sm = getSystemService(ShortcutManager.class);
            return sm != null && sm.isRequestPinShortcutSupported();
        } catch (RuntimeException e) {
            return false;
        }
    }

    /** Asks the launcher to pin a "Lillith" home-screen shortcut (the system shows its own confirm dialog). */
    private void requestPinShortcut() {
        if (!canPinShortcut()) return;
        try {
            Intent open = new Intent(this, SetupActivity.class).setAction(Intent.ACTION_MAIN);
            ShortcutInfo info = new ShortcutInfo.Builder(this, "lillith_home")
                    .setShortLabel("Lillith")
                    .setLongLabel("Lillith setup")
                    .setIcon(Icon.createWithResource(this, pinIconRes()))
                    .setIntent(open)
                    .build();
            getSystemService(ShortcutManager.class).requestPinShortcut(info, null);
        } catch (RuntimeException e) {
            // Launcher refused (or no foreground); the app-drawer icon still works.
        }
    }

    /** The chosen launcher icon (falls back to the app icon). */
    private int pinIconRes() {
        int res = iconRes(Prefs.icon(this));
        return res != 0 ? res : getApplicationInfo().icon;
    }

    /** First run only: offer the home-screen shortcut once after she first starts. */
    private void offerPinShortcutOnce() {
        if (Prefs.get(this).getBoolean(Prefs.KEY_PIN_OFFERED, false)) return;
        Prefs.get(this).edit().putBoolean(Prefs.KEY_PIN_OFFERED, true).apply();
        requestPinShortcut();
    }

    private void toggle() {
        if (OverlayService.running) {
            startService(new Intent(this, OverlayService.class).setAction(OverlayService.ACTION_STOP));
            OverlayService.running = false;
            refresh();
            return;
        }
        busy = true;
        progress.setVisibility(View.VISIBLE);
        refresh();
        new Thread(() -> {
            String err = null;
            try {
                AssetInstaller.install(this, (done, total) -> runOnUiThread(() -> {
                    progress.setMax(total);
                    progress.setProgress(done);
                    startStatus.setText("Unpacking her clips… " + done + "/" + total);
                }));
            } catch (Throwable e) {
                err = CrashLog.caught(this, "background task", e);
            }
            final String fe = err;
            runOnUiThread(() -> {
                busy = false;
                progress.setVisibility(View.GONE);
                if (fe != null) {
                    startStatus.setText("Couldn't unpack clips: " + fe);
                } else {
                    startStatus.setText("Tap her to play, hold for the menu, drag to move her.");
                    Prefs.get(this).edit().putBoolean(Prefs.KEY_SETUP_DONE, true).apply();
                    startForegroundService(new Intent(this, OverlayService.class));
                    OverlayService.running = true;
                    offerPinShortcutOnce();
                }
                refresh();
            });
        }).start();
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        try {
            if (req != REQ_PICK_MODEL || res != RESULT_OK || data == null || data.getData() == null) return;
            importModel(data.getData());
        } catch (Throwable e) {
            busy = false;
            if (progress != null) progress.setVisibility(View.GONE);
            String m = CrashLog.caught(this, "onActivityResult(" + req + ")", e);
            safeRefresh();
            CrashLog.showError(this, "Couldn't use that file", m);
        }
    }

    /**
     * Copies the picked GGUF into app storage, entirely off the UI thread:
     * the provider queries (name, size), a free-space check, a GGUF magic check,
     * then a streamed copy to "name.part" (renamed when complete) with throttled
     * progress. Every failure, Errors included, ends as an on-screen message
     * and a crash-log entry instead of closing the app.
     */
    private void importModel(Uri uri) {
        if (busy || importing) return;
        importing = true;
        busy = true;
        progress.setVisibility(View.VISIBLE);
        progress.setMax(1000);
        progress.setProgress(0);
        safeRefresh();
        modelStatus.setText("Reading the file…");
        new Thread(() -> {
            String err = null;
            File done = null;
            File part = null;
            try {
                // A grant that survives a process restart while we copy (best effort:
                // not every provider offers persistable grants).
                try {
                    getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                } catch (Throwable ignored) {
                }
                String name = ModelConfig.ggufName(displayName(uri));
                if (name == null) {
                    throw new java.io.IOException("that isn't a .gguf file (" + displayName(uri) + ")");
                }
                long total = size(uri);
                File dir = new File(getFilesDir(), "models");
                //noinspection ResultOfMethodCallIgnored
                dir.mkdirs();
                if (!dir.isDirectory()) throw new java.io.IOException("can't create " + dir);
                String safe = name; // already sanitized by ggufName
                done = new File(dir, safe);
                part = new File(dir, safe + ".part");
                //noinspection ResultOfMethodCallIgnored
                part.delete();
                String old = Prefs.modelPath(this);
                long reclaim = old != null && old.equals(done.getAbsolutePath()) ? new File(old).length() : 0;
                long free = dir.getUsableSpace() + reclaim;
                long margin = 200L * 1024 * 1024;
                if (total > 0 && total + margin > free) {
                    throw new java.io.IOException(String.format(java.util.Locale.US,
                            "not enough free space: the model is %.2f GB but only %.2f GB is free on the phone",
                            total / 1e9, Math.max(0, free - margin) / 1e9));
                }
                long copied = 0;
                try (InputStream in = getContentResolver().openInputStream(uri);
                     OutputStream os = new FileOutputStream(part)) {
                    if (in == null) throw new java.io.IOException("the file manager wouldn't open the file");
                    byte[] buf = new byte[1 << 20];
                    int n = readFully(in, buf);
                    if (n < 4 || buf[0] != 'G' || buf[1] != 'G' || buf[2] != 'U' || buf[3] != 'F') {
                        throw new java.io.IOException("the file doesn't start with the GGUF header; is it a complete .gguf?");
                    }
                    long lastUi = 0;
                    while (n > 0) {
                        os.write(buf, 0, n);
                        copied += n;
                        long now = android.os.SystemClock.uptimeMillis();
                        if (now - lastUi > 250) {
                            lastUi = now;
                            final long d = copied;
                            runOnUiThread(() -> {
                                if (total > 0) progress.setProgress((int) Math.min(1000, d * 1000 / total));
                                modelStatus.setText(total > 0
                                        ? String.format(java.util.Locale.US, "Copying model into Lillith… %.1f / %.1f GB", d / 1e9, total / 1e9)
                                        : String.format(java.util.Locale.US, "Copying model into Lillith… %.1f GB", d / 1e9));
                            });
                        }
                        n = in.read(buf);
                        if (n == 0) n = in.read(buf); // some providers return 0 once
                    }
                    os.flush();
                    if (os instanceof FileOutputStream) ((FileOutputStream) os).getFD().sync();
                }
                // Providers may report no size or a wrong one: the GGUF itself decides. Its header
                // and every tensor must fit in what was copied (a short copy fails here).
                if (total > 0 && copied != total) {
                    android.util.Log.w("lillith_setup", "provider said " + total + " bytes, copied " + copied);
                }
                String bad = LocalLlm.check(part.getAbsolutePath());
                if (bad != null) {
                    throw new java.io.IOException("the copied file isn't a complete GGUF (" + bad + ")");
                }
                //noinspection ResultOfMethodCallIgnored
                done.delete();
                if (!part.renameTo(done)) throw new java.io.IOException("can't rename " + part.getName());
            } catch (Throwable e) {
                err = CrashLog.caught(this, "model import", e);
                if (part != null) //noinspection ResultOfMethodCallIgnored
                    part.delete();
                done = null;
            }
            if (err == null && done != null) {
                // saved here, not on the UI thread: it sticks even if setup was closed or rotated meanwhile
                String old = Prefs.modelPath(this);
                // replace an earlier picked copy; a downloaded model stays (switch back in Model)
                if (old != null && !old.equals(done.getAbsolutePath())
                        && new File(old).getParentFile() != null
                        && new File(old).getParentFile().equals(new File(getFilesDir(), "models")))
                    //noinspection ResultOfMethodCallIgnored
                    new File(old).delete();
                Prefs.get(this).edit().putString(Prefs.KEY_MODEL, done.getAbsolutePath())
                        .remove(Prefs.KEY_MODEL_LOADING).commit();
            }
            importing = false;
            final String fe = err;
            runOnUiThread(() -> {
                try {
                    busy = false;
                    if (isDestroyed()) return;
                    progress.setVisibility(View.GONE);
                    safeRefresh();
                    if (fe != null) {
                        modelStatus.setText("Copy failed: " + fe);
                        CrashLog.showError(this, "Couldn't add that model", fe);
                    }
                } catch (Throwable e) {
                    CrashLog.caught(this, "model import (UI)", e);
                }
            });
        }, "lillith-model-import").start();
    }

    /** Fills as much of {@code buf} as the stream gives before EOF (for the header check). */
    private static int readFully(InputStream in, byte[] buf) throws java.io.IOException {
        int off = 0;
        while (off < buf.length) {
            int n = in.read(buf, off, buf.length - off);
            if (n < 0) break;
            off += n;
        }
        return off;
    }

    static boolean isUncensored(String fileName) {
        String n = fileName.toLowerCase(java.util.Locale.ROOT);
        for (String k : UNCENSORED) {
            if (n.contains(k)) return true;
        }
        return false;
    }

    /** refresh() that can't take the activity down. */
    private void safeRefresh() {
        try {
            refresh();
        } catch (Throwable e) {
            CrashLog.caught(this, "refresh", e);
        }
    }

    private String displayName(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, null, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                int i = c.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (i >= 0) return c.getString(i);
            }
        } catch (Exception ignored) {
        }
        return uri.getLastPathSegment();
    }

    private long size(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, null, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                int i = c.getColumnIndex(OpenableColumns.SIZE);
                if (i >= 0) return c.getLong(i);
            }
        } catch (Exception ignored) {
        }
        return -1;
    }

    @Override
    public void onRequestPermissionsResult(int req, String[] p, int[] r) {
        refresh();
        if (req == REQ_NOTIFY) {
            maybeAutoStartPack();
            startPackPoll();
        }
    }

    private TextView title(String s, int sp) {
        return Ui.sectionTitle(this, s, sp);
    }

    private TextView text(String s) {
        TextView t = Ui.body(this, s);
        t.setTextSize(15);
        return t;
    }

    private TextView pickStatus;
    private TextView outfitStatus;
    private TextView voiceStatus;

    private void updateVoiceStatus() {
        voiceStatus.setText(VoicePicker.status(this));
    }

    private void updateOutfitStatus() {
        outfitStatus.setText(OutfitChoice.status(Prefs.outfit(this), OutfitPicker.list(this)));
    }

    private void updatePickStatus() {
        String pinned = Prefs.pinnedClip(this);
        pickStatus.setText(pinned == null
                ? "Automatic: she picks, with her sexy clips coming up most."
                : "She keeps playing: " + ClipChoice.pretty(pinned) + " (pick Automatic to let her choose again).");
    }

    private void showClipPicker() {
        java.util.List<String> poses = new java.util.ArrayList<>();
        File f = new File(getFilesDir(), ClipChoice.NAMES_FILE);
        if (f.isFile()) {
            try (InputStream in = new java.io.FileInputStream(f)) {
                java.io.ByteArrayOutputStream bo = new java.io.ByteArrayOutputStream();
                byte[] buf = new byte[8192];
                int n;
                while ((n = in.read(buf)) > 0) bo.write(buf, 0, n);
                poses = ClipChoice.poses(new String(bo.toByteArray(), java.nio.charset.StandardCharsets.UTF_8));
            } catch (java.io.IOException ignored) {
            }
        }
        if (poses.isEmpty()) {
            Toast.makeText(this, "Start Lillith once first, so her clip list is ready", Toast.LENGTH_LONG).show();
            return;
        }
        final java.util.List<String> names = poses;
        String[] items = new String[names.size() + 1];
        items[0] = "Automatic (sexy-weighted)";
        for (int i = 0; i < names.size(); i++) items[i + 1] = ClipChoice.pretty(names.get(i));
        new android.app.AlertDialog.Builder(this)
                .setTitle("Pick a clip")
                .setItems(items, (d, which) -> {
                    android.content.SharedPreferences.Editor e = Prefs.get(this).edit();
                    if (which == 0) e.remove(Prefs.KEY_PINNED_CLIP);
                    else e.putString(Prefs.KEY_PINNED_CLIP, names.get(which - 1));
                    e.apply();
                    if (OverlayService.running) {
                        startService(new Intent(this, OverlayService.class).setAction(OverlayService.ACTION_PIN));
                    }
                    updatePickStatus();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private Button button(String s, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setOnClickListener(l);
        return b;
    }
}
