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
            engine.setProposalSink(new com.kokannadian.lillith.swarm.SwarmEngine.ProposalSink() {
                public void swarmReply(String bot, String reply) {
                    com.kokannadian.lillith.swarm.DeviceAccess a = DeviceAccessHost.access(app);
                    if (a.master()) a.offerModelReply(com.kokannadian.lillith.swarm.DeviceAccess.Source.SWARM_REPLY, bot, reply);
                }
                public boolean proposalsOn() {
                    return !DeviceAccessHost.access(app).modelInstructions().isEmpty();
                }
            });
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

    private static final String KEY_LIFE_MIN = "swarm_life_limit_min";

    /** Swarm lifespan in minutes (default 30, 1..240). */
    public static int lifeLimitMinutes(Context c) {
        int m = Prefs.get(c).getInt(KEY_LIFE_MIN, 30);
        return Math.max(1, Math.min(240, m));
    }

    public static int setLifeLimitMinutes(Context c, int m) {
        m = Math.max(1, Math.min(240, m));
        Prefs.get(c).edit().putInt(KEY_LIFE_MIN, m).apply();
        return m;
    }

    /** The "Offline bots" switch on the Offline & Entitlements screen (off by default). */
    public static boolean botsOn(Context c) {
        return Prefs.get(c).getBoolean(OfflineActivity.KEY_BOTS, false);
    }

    public static void setBotsOn(Context c, boolean on) {
        Prefs.get(c).edit().putBoolean(OfflineActivity.KEY_BOTS, on).apply();
    }
}
