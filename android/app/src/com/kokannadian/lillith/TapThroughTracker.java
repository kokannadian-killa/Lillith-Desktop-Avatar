package com.kokannadian.lillith;

import java.util.HashMap;
import java.util.Map;

/**
 * Which of Lillith's screens are resumed, by activity identity, so "chat active" and "over our own
 * app" survive rotation (the new instance resumes before or after the old one stops), opening the
 * menu from chat, and an activity being destroyed. Pure Java.
 */
final class TapThroughTracker {
    /** Process-wide: fed from LillithApp's lifecycle callbacks, so it is right even if the overlay starts later. */
    static final TapThroughTracker GLOBAL = new TapThroughTracker();
    private static final java.util.List<Runnable> listeners = new java.util.ArrayList<>();

    static void listen(Runnable r) {
        if (!listeners.contains(r)) listeners.add(r);
    }

    static void unlisten(Runnable r) {
        listeners.remove(r);
    }

    static void changed() {
        for (Runnable r : new java.util.ArrayList<>(listeners)) r.run();
    }

    private final Map<Object, Boolean> resumed = new HashMap<>(); // identity -> multi-window
    private final Map<Object, Boolean> chat = new HashMap<>();

    void resumed(Object activity, boolean isChat, boolean multiWindow) {
        resumed.put(activity, multiWindow);
        if (isChat) chat.put(activity, multiWindow);
    }

    void paused(Object activity) {
        resumed.remove(activity);
        chat.remove(activity);
    }

    boolean chatActive() {
        return !chat.isEmpty();
    }

    /** One of our screens is resumed and fills the screen (not split-screen / freeform). */
    boolean overOwnApp() {
        for (Boolean mw : resumed.values()) {
            if (!mw) return true;
        }
        return false;
    }
}
