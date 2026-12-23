package com.kokannadian.lillith;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;

/** Long-press menu (the desktop right-click menu, trimmed for a phone), in Lillith's desktop look. */
public final class MenuActivity extends Activity {
    private static final String[] ITEMS = {"Chat with Lily", "Blow a kiss", "Wave", "Dance", "Settings", "Hide Lillith", "Security (QuantumSec)", "Outfit", "Offline & Entitlements", "Swarm", "What she knows", "Clip creator", "Device access"};
    private static final String[] CLIPS = {null, "blow_kiss", "wave", "sway_dance", null, null, null, null, null, null, null, null};
    /** Menu sections, as indexes into {@link #ITEMS}. */
    private static final String[] GROUPS = {"Talk", "Poses", "Lillith"};
    private static final int[][] GROUP_ITEMS = {{0}, {1, 2, 3}, {7, 4, 6, 8, 9, 10, 11, 12, 5}};

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        setTitle("Lillith");
        boolean on = OverlayService.running;
        String model = Prefs.modelPath(this);
        boolean hasModel = model != null && new File(model).isFile();
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        int pad = Ui.dp(this, 14);
        col.setPadding(pad, pad, pad, pad);
        LinearLayout pills = new LinearLayout(this);
        pills.setOrientation(LinearLayout.VERTICAL);
        pills.setGravity(Gravity.END);
        pills.addView(Ui.pill(this, on ? "● On screen" : "○ Hidden", on ? Ui.OK : Ui.TEXT_MUTE));
        TextView mp = Ui.pill(this, hasModel ? "Model ready" : "No model", hasModel ? Ui.VIOLET : Ui.WARN);
        LinearLayout.LayoutParams mpl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        mpl.topMargin = Ui.dp(this, 4);
        pills.addView(mp, mpl);
        col.addView(Ui.header(this, "Lillith", "What would you like?", pills));
        for (int g = 0; g < GROUPS.length; g++) {
            LinearLayout card = Ui.card(this);
            card.addView(Ui.sectionTitle(this, GROUPS[g], 14));
            for (int pos : GROUP_ITEMS[g]) {
                Button row = new Button(this);
                row.setText(ITEMS[pos]);
                Ui.ghost(row);
                if (pos == 5) Ui.primary(row, true);
                row.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
                row.setOnClickListener(v -> act(pos));
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                lp.topMargin = Ui.dp(this, 6);
                card.addView(row, lp);
            }
            col.addView(card);
        }
        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
        getWindow().setLayout((int) (getResources().getDisplayMetrics().widthPixels * 0.92f),
                ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    private void act(int pos) {
        if (pos == 0) {
            startActivity(new Intent(this, ChatActivity.class));
        } else if (pos == 4) {
            startActivity(new Intent(this, SetupActivity.class));
        } else if (pos == 7) {
            OutfitPicker.show(this, this::finish);
            return;
        } else if (pos == 8) {
            startActivity(new Intent(this, OfflineActivity.class));
        } else if (pos == 9) {
            startActivity(new Intent(this, com.kokannadian.lillith.swarm.SwarmActivity.class));
        } else if (pos == 10) {
            startActivity(new Intent(this, MemoryActivity.class));
        } else if (pos == 11) {
            startActivity(new Intent(this, ClipCreatorActivity.class));
        } else if (pos == 12) {
            startActivity(new Intent(this, DeviceAccessActivity.class));
        } else if (pos == 6) {
            startActivity(new Intent(this, com.kokannadian.lillith.qsec.SecurityActivity.class));
        } else if (pos == 5) {
            startService(new Intent(this, OverlayService.class).setAction(OverlayService.ACTION_STOP));
        } else {
            startService(new Intent(this, OverlayService.class)
                    .setAction(OverlayService.ACTION_REACT)
                    .putExtra(OverlayService.EXTRA_CLIP, CLIPS[pos]));
        }
        finish();
    }
}
