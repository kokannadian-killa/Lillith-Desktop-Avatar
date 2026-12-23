package com.kokannadian.lillith;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Typeface;
import android.os.Bundle;
import android.text.InputType;
import android.view.View;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

/**
 * "Offline &amp; Entitlements": local-only mode (on by default), the loopback-only local LLM
 * endpoint, opt-in offline bots (off by default), and the informational tier. Everything stays on
 * this phone; nothing here makes a network call. Tiers never take away anything that works today.
 * The developer drawer is only built when {@link DevFlags#DEV_DRAWER} is true (off in shipped APKs).
 */
public final class OfflineActivity extends Activity {
    static final String KEY_LOCAL_ONLY = "offline_local_only";
    static final String KEY_BOTS = "offline_bots_enabled";
    static final String KEY_ENDPOINT = "offline_local_llm_endpoint";
    static final String KEY_DEV_TIER = "offline_dev_tier_override";
    static final String KEY_DEV_MOCK = "offline_dev_mock_auth";
    static final String KEY_DEV_SIM = "offline_dev_offline_sim";
    static final String CACHE_FILE = "entitlements-cache.txt";

    private TextView status;
    private TextView endpointStatus;

    static long now() {
        return System.currentTimeMillis() / 1000L;
    }

    static OfflineEntitlements.Snapshot cached(Context c) {
        File f = new File(c.getFilesDir(), CACHE_FILE);
        if (!f.isFile() || f.length() > 64 * 1024) return null;
        try {
            return OfflineEntitlements.parseCache(new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8), now());
        } catch (Exception e) {
            return null; // unreadable = no usable cache
        }
    }

    static boolean offlineNow(Context c) {
        SharedPreferences p = Prefs.get(c);
        return p.getBoolean(KEY_LOCAL_ONLY, true) || (DevFlags.DEV_DRAWER && p.getBoolean(KEY_DEV_SIM, false));
    }

    static OfflineEntitlements.Read read(Context c) {
        String over = DevFlags.DEV_DRAWER ? Prefs.get(c).getString(KEY_DEV_TIER, "real") : null;
        return OfflineEntitlements.decide(cached(c), offlineNow(c), now(), DevFlags.DEV_DRAWER, over);
    }

    static void writeCache(Context c, String tier) {
        try (FileOutputStream out = new FileOutputStream(new File(c.getFilesDir(), CACHE_FILE))) {
            out.write(OfflineEntitlements.formatCache(new OfflineEntitlements.Snapshot(tier, now(),
                    OfflineEntitlements.DEFAULT_TTL_SECS)).getBytes(StandardCharsets.UTF_8));
        } catch (Exception ignored) {
        }
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        float dp = getResources().getDisplayMetrics().density;
        int pad = (int) (16 * dp);
        SharedPreferences prefs = Prefs.get(this);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        col.addView(title("Offline & Entitlements", 22));
        col.addView(text("Lillith works fully on this phone. Nothing on this screen talks to the internet, "
                + "Google or Play. Your tier is only information: it never takes away anything that works today."));

        status = text("");
        col.addView(status);

        CheckBox local = new CheckBox(this);
        local.setText("Local-only mode (stay on this phone)");
        local.setChecked(prefs.getBoolean(KEY_LOCAL_ONLY, true));
        local.setOnCheckedChangeListener((v, on) -> {
            prefs.edit().putBoolean(KEY_LOCAL_ONLY, on).apply();
            refresh();
        });
        col.addView(local);

        CheckBox bots = new CheckBox(this);
        bots.setText("Offline bots: let the swarm work on goals (opt-in, uses the local model)");
        bots.setChecked(prefs.getBoolean(KEY_BOTS, false));
        bots.setOnCheckedChangeListener((v, on) -> {
            prefs.edit().putBoolean(KEY_BOTS, on).apply();
            if (!on) SwarmHost.engine(this).stopAll(); // turning it off ends a run in progress
        });
        col.addView(bots);

        col.addView(title("Local model endpoint (loopback only)", 18));
        EditText ep = new EditText(this);
        ep.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        ep.setSingleLine(true);
        ep.setText(OfflineEntitlements.effectiveEndpoint(prefs.getString(KEY_ENDPOINT, OfflineEntitlements.DEFAULT_ENDPOINT)));
        col.addView(ep);
        endpointStatus = text("");
        col.addView(endpointStatus);
        col.addView(button("Save endpoint", v -> {
            String s = ep.getText().toString().trim();
            if (OfflineEntitlements.isLoopbackEndpoint(s)) {
                prefs.edit().putString(KEY_ENDPOINT, s).apply();
                endpointStatus.setText("Saved: " + s);
            } else {
                endpointStatus.setText("Rejected: the local model endpoint must be on this phone "
                        + "(127.0.0.1, localhost or [::1]).");
            }
        }));

        if (DevFlags.DEV_DRAWER) addDevDrawer(col, prefs);

        col.addView(button("Close", v -> finish()));
        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
        refresh();
    }

    @Override
    protected void onResume() {
        super.onResume();
        refresh();
    }

    private void refresh() {
        if (status == null) return;
        OfflineEntitlements.Read r = read(this);
        OfflineEntitlements.Identity who = OfflineEntitlements.identity(DevFlags.DEV_DRAWER,
                Prefs.get(this).getBoolean(KEY_DEV_MOCK, false));
        status.setText("Signed in as: " + who.displayName + "\nTier: " + r.tier + " (" + r.source + ")"
                + "\nLocal-only mode: " + (Prefs.get(this).getBoolean(KEY_LOCAL_ONLY, true) ? "on" : "off")
                + "\nCached tier lasts 24 h, plus 24 h offline grace, then the local default (ultra).");
    }

    /** Developer drawer: compiled in only for builds with DevFlags.DEV_DRAWER = true. */
    private void addDevDrawer(LinearLayout col, SharedPreferences prefs) {
        col.addView(title("Developer drawer (debug builds only)", 18));
        String[] tiers = {"real", "free", "pro", "ultra"};
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        for (String t : tiers) {
            row.addView(button("Tier: " + t, v -> {
                prefs.edit().putString(KEY_DEV_TIER, t).apply();
                refresh();
            }));
        }
        col.addView(row);
        CheckBox mock = new CheckBox(this);
        mock.setText("Mock auth (test user)");
        mock.setChecked(prefs.getBoolean(KEY_DEV_MOCK, false));
        mock.setOnCheckedChangeListener((v, on) -> {
            prefs.edit().putBoolean(KEY_DEV_MOCK, on).apply();
            refresh();
        });
        col.addView(mock);
        CheckBox sim = new CheckBox(this);
        sim.setText("Simulate offline");
        sim.setChecked(prefs.getBoolean(KEY_DEV_SIM, false));
        sim.setOnCheckedChangeListener((v, on) -> {
            prefs.edit().putBoolean(KEY_DEV_SIM, on).apply();
            refresh();
        });
        col.addView(sim);
        col.addView(button("Refresh cache (re-stamp the current tier)", v -> {
            writeCache(this, read(this).tier);
            refresh();
        }));
        col.addView(button("Clear cache", v -> {
            //noinspection ResultOfMethodCallIgnored
            new File(getFilesDir(), CACHE_FILE).delete();
            refresh();
        }));
    }

    private TextView title(String s, int sp) {
        TextView t = text(s);
        t.setTextSize(sp);
        t.setTypeface(Typeface.DEFAULT_BOLD);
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
