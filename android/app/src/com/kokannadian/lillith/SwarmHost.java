package com.kokannadian.lillith;

import android.content.Context;
import android.content.Intent;

import com.kokannadian.lillith.swarm.SwarmEngine;

import java.io.File;

/** The one swarm engine for this app process, plus the "Offline bots" on/off switch. */
public final class SwarmHost {
    private static SwarmEngine engine;
    private static SwarmModel model;

    private SwarmHost() {}

    public static synchronized SwarmEngine engine(Context c) {
        if (engine == null) {
            Context app = c.getApplicationContext();
            model = new SwarmModel(app);
            engine = new SwarmEngine(new File(app.getFilesDir(), "swarm"), model, model, clip -> react(app, clip));
            engine.setModelCancel(model::cancel);
        }
        return engine;
    }

    /** Avatar reaction through the overlay's existing REACT action, only while she is on screen. */
    static void react(Context app, String clip) {
        if (!OverlayService.running) return;
        try {
            app.startService(new Intent(app, OverlayService.class)
                    .setAction(OverlayService.ACTION_REACT)
                    .putExtra(OverlayService.EXTRA_CLIP, clip));
        } catch (RuntimeException ignored) {
        }
    }

    /** The "Offline bots" switch on the Offline & Entitlements screen (off by default). */
    public static boolean botsOn(Context c) {
        return Prefs.get(c).getBoolean(OfflineActivity.KEY_BOTS, false);
    }

    public static void setBotsOn(Context c, boolean on) {
        Prefs.get(c).edit().putBoolean(OfflineActivity.KEY_BOTS, on).apply();
    }
}
