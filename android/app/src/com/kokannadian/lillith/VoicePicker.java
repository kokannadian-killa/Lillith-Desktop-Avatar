package com.kokannadian.lillith;

import android.app.Activity;
import android.app.AlertDialog;

import com.kokannadian.lillith.voice.VoiceChoices;

import java.util.List;

/**
 * "Her voice" picker (the desktop settings Voice > "Her voice"): Candi (default) and the other
 * voices, the current pick checked. Saved in {@link Prefs} and loaded by {@link LillithVoice} at once.
 */
final class VoicePicker {
    private VoicePicker() {}

    static String status(android.content.Context c) {
        VoiceChoices.Choice v = VoiceChoices.byKey(Prefs.voiceChoice(c));
        return "Now: " + v.label + " - " + v.description;
    }

    static void show(Activity a, Runnable done) {
        List<VoiceChoices.Choice> list = VoiceChoices.selectable();
        String saved = Prefs.voiceChoice(a);
        String[] items = new String[list.size()];
        int checked = 0;
        for (int i = 0; i < items.length; i++) {
            items[i] = list.get(i).label;
            if (list.get(i).key.equals(saved)) checked = i;
        }
        new AlertDialog.Builder(a)
                .setTitle("Her voice")
                .setSingleChoiceItems(items, checked, (d, which) -> {
                    LillithVoice.get(a).setVoice(list.get(which).key);
                    d.dismiss();
                    if (done != null) done.run();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }
}
