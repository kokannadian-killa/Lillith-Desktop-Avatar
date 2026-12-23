package com.kokannadian.lillith;

import android.content.Context;

import com.kokannadian.lillith.swarm.SwarmEngine;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * The swarm's model: the GGUF the app already has loaded (LocalLlm, in-process llama.cpp).
 * It never loads a model itself and never touches the network. Only one swarm request runs at a
 * time, and chat comes first: a swarm request waits while chat is busy, and if chat starts while a
 * swarm request is generating, that request stops early and is asked again after chat is done.
 * Stopping ends only the swarm's own call, through its stream callback returning false, so chat's
 * Stop button and the safeword behave exactly as before.
 */
final class SwarmModel implements SwarmEngine.Model, SwarmEngine.ChatGate {
    private final Context app;
    private volatile boolean inCall;
    private volatile boolean cancelCall;

    SwarmModel(Context c) {
        app = c.getApplicationContext();
    }

    private String path() {
        String p = Prefs.modelPath(app);
        return p != null && new File(p).isFile() ? p : null;
    }

    @Override
    public boolean loaded() {
        String p = path();
        return p != null && LocalLlm.loaded(p);
    }

    @Override
    public boolean chatBusy() {
        return ChatActivity.thinking;
    }

    /** Ends the swarm's own model call, if one is running. */
    void cancel() {
        if (inCall) cancelCall = true;
    }

    @Override
    public String complete(String system, String user, int maxTokens, SwarmEngine.Cancel cancel) throws Exception {
        for (int attempt = 0; attempt < 20; attempt++) {
            String p = path();
            if (p == null || !LocalLlm.loaded(p)) throw new IllegalStateException("no model is loaded");
            while (chatBusy()) {
                if (cancel.cancelled()) throw new InterruptedException("stopped");
                Thread.sleep(200);
            }
            LocalLlm llm = LocalLlm.get(app, p, ModelConfig.active(app));
            ModelConfig cfg = ModelConfig.active(app).copy();
            cfg.maxTokens = Math.max(16, Math.min(maxTokens, 512));
            List<String[]> turns = new ArrayList<>();
            turns.add(new String[]{"system", system});
            turns.add(new String[]{"user", user});
            cancelCall = false;
            inCall = true;
            boolean yielded;
            LocalLlm.Reply r;
            try {
                r = llm.chat(turns, cfg, soFar -> !(cancelCall || cancel.cancelled() || chatBusy()));
            } finally {
                inCall = false;
            }
            yielded = r.stopped && !cancelCall && !cancel.cancelled() && chatBusy();
            if (cancelCall || cancel.cancelled()) throw new InterruptedException("stopped");
            if (yielded) continue; // chat went first; ask again afterwards
            if (r.stopped) throw new InterruptedException("stopped");
            if (r.failed) throw new IllegalStateException(r.why == null ? "model error" : r.why);
            return r.text;
        }
        throw new IllegalStateException("chat kept the model busy; try again later");
    }
}
