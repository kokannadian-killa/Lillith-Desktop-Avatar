package com.kokannadian.lillith.voice;

/**
 * Her top slips: when a clip with "oops" in its name starts, the voice performs {@link #LINE}.
 * Same limits as the desktop overlay (run.rs poll_oops):
 * <ul>
 *   <li>once per clip start (a clip that keeps playing does not repeat it);</li>
 *   <li>on her own, at most once every 10 minutes;</li>
 *   <li>always when the user picked the clip;</li>
 *   <li>never after the safeword (hushed), while she talks, or while she sleeps.</li>
 * </ul>
 * Pure Java, clock passed in (JVM-tested).
 */
public final class OopsCue {
    public static final String LINE = "[her top slips, oops]";
    public static final long EVERY_MS = 600_000;
    /** A user pick counts as "picked" for this long (desktop USER_POSE_HOLD_S). */
    public static final long PICK_HOLD_MS = 8_000;

    private boolean on;
    private long next;
    private long pickedUntil = Long.MIN_VALUE;

    /** The user picked a clip (menu, settings, pin). */
    public void userPicked(long now) {
        pickedUntil = now + PICK_HOLD_MS;
    }

    /**
     * Call every frame with the clip on screen.
     * @return true if the oops performance should be spoken now
     */
    public boolean poll(long now, String clip, boolean hushed, boolean talking, boolean asleep) {
        boolean isOn = clip != null && clip.contains("oops");
        boolean started = isOn && !on;
        on = isOn;
        if (!started) return false;
        boolean picked = now < pickedUntil;
        if (hushed || asleep || talking) return false;
        if (now < next && !picked) return false;
        next = now + EVERY_MS;
        return true;
    }
}
