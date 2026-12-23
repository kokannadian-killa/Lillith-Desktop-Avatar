package com.kokannadian.lillith;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.List;

/**
 * "Outfit" picker (the desktop's right-click Avatar > Outfit): Auto (by date), Off and each outfit,
 * the current pick checked. The pick is saved in {@link Prefs} and applied to the running overlay
 * at once ({@link OverlayService#ACTION_OUTFIT}); a hand pick stays on across restarts.
 */
final class OutfitPicker {
    private OutfitPicker() {}

    /** The outfits the overlay last published, else the bundled list. */
    static List<OutfitChoice.Outfit> list(Context c) {
        File f = new File(c.getFilesDir(), OutfitChoice.OUTFITS_FILE);
        String text = null;
        if (f.isFile()) {
            try (InputStream in = new FileInputStream(f)) {
                ByteArrayOutputStream bo = new ByteArrayOutputStream();
                byte[] buf = new byte[4096];
                int n;
                while ((n = in.read(buf)) > 0) bo.write(buf, 0, n);
                text = new String(bo.toByteArray(), StandardCharsets.UTF_8);
            } catch (IOException ignored) {
            }
        }
        return OutfitChoice.parse(text);
    }

    /** Shows the picker; {@code done} runs after a choice is saved (and applied). */
    static void show(Activity a, Runnable done) {
        List<OutfitChoice.Outfit> outfits = list(a);
        String saved = Prefs.outfit(a);
        List<String> values = OutfitChoice.rowValues(saved, outfits);
        String[] items = new String[values.size()];
        for (int i = 0; i < items.length; i++) items[i] = OutfitChoice.rowLabel(values.get(i), outfits);
        new AlertDialog.Builder(a)
                .setTitle("Outfit")
                .setSingleChoiceItems(items, values.indexOf(saved), (d, which) -> {
                    SharedPreferences.Editor e = Prefs.get(a).edit();
                    e.putString(Prefs.KEY_OUTFIT, values.get(which));
                    e.apply();
                    if (OverlayService.running) {
                        a.startService(new Intent(a, OverlayService.class).setAction(OverlayService.ACTION_OUTFIT));
                    }
                    d.dismiss();
                    if (done != null) done.run();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }
}
