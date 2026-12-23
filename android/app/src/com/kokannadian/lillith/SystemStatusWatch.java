package com.kokannadian.lillith;

import android.content.Context;
import android.os.Handler;
import android.os.SystemClock;

/**
 * Samples phone status on a slow timer while the overlay is up and asks
 * the engine to play a reaction clip when the reactor says so.
 */
final class SystemStatusWatch {
    interface Player {
        void play(String clip);
    }

    private final Context app;
    private final Handler main;
    private final Player player;
    private final SystemStatusReactor reactor = new SystemStatusReactor();
    private final Runnable tick;
    private boolean stopped;

    SystemStatusWatch(Context ctx, Handler main, Player player) {
        this.app = ctx.getApplicationContext();
        this.main = main;
        this.player = player;
        this.tick = this::tick;
    }

    void start() {
        stopped = false;
        main.post(tick);
    }

    void stop() {
        stopped = true;
        main.removeCallbacks(tick);
    }

    private void tick() {
        if (stopped) return;
        if (SystemStatusPrefs.enabled(app)) {
            String clip = reactor.step(SystemStatusReader.read(app), SystemClock.elapsedRealtime());
            if (clip != null) player.play(clip);
        }
        if (!stopped) main.postDelayed(tick, SystemStatus.POLL_MS);
    }
}
