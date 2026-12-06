package com.kokannadian.lillith;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** The clips offered by the settings "Pick a clip" list, from the engine's clip-name file. */
final class ClipChoice {
    /** File in filesDir the overlay writes (the clips the engine can play now, one per line). */
    static final String NAMES_FILE = "clip-names.txt";

    private ClipChoice() {}

    /** Poses worth pinning: no transition blends, status-event icons, drag or locomotion clips. */
    static boolean isPose(String name) {
        return !(name.isEmpty() || name.startsWith("blend_") || name.startsWith("event_")
                || name.startsWith("drag_held") || name.startsWith("walk") || name.startsWith("run"));
    }

    /** The poses in the newline-separated {@code names}, in the given (sorted) order. */
    static List<String> poses(String names) {
        List<String> out = new ArrayList<>();
        if (names == null) return out;
        for (String n : names.split("\n")) {
            n = n.trim();
            if (isPose(n)) out.add(n);
        }
        return out;
    }

    /** "idle_tease_fan_flustered" -> "idle tease fan flustered". */
    static String pretty(String name) {
        return name.replace('_', ' ').toLowerCase(Locale.ROOT).trim();
    }
}
