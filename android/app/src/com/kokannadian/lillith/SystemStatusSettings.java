package com.kokannadian.lillith;

import android.content.Context;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Setup-screen toggle for the on-device battery / charging / thermal feed. */
final class SystemStatusSettings {
    private SystemStatusSettings() {}

    /**
     * Adds a numbered "System status" section to {@code col}. Returns the
     * next section number (for "Go").
     */
    static int addSection(Context c, LinearLayout col, int number) {
        col.addView(Ui.sectionTitle(c, number + ". System status", 18));

        TextView blurb = new TextView(c);
        blurb.setTextColor(Ui.TEXT_DIM);
        blurb.setText("Lily can notice this phone's battery, charging, and heat "
                + "(so she can answer \"how's my system\" and react with a clip she already has). "
                + "Everything is read on the device; nothing is sent anywhere.");
        blurb.setTextSize(15);
        col.addView(blurb);

        CheckBox box = new CheckBox(c);
        box.setText("Let Lily notice battery, charging, and heat");
        box.setTextSize(15);
        box.setChecked(SystemStatusPrefs.enabled(c));
        box.setOnCheckedChangeListener((v, on) -> SystemStatusPrefs.setEnabled(c, on));
        col.addView(box);
        return number + 1;
    }
}
