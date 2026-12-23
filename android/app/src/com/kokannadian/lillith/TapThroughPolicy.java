package com.kokannadian.lillith;

/**
 * Pure state logic for letting taps through Lillith's floating window while the keyboard is up
 * or her chat is open (no Android types, so tapthrough-tests.sh runs it on the host JVM).
 */
final class TapThroughPolicy {
    private TapThroughPolicy() {}

    /** Debounce for turning pass-through on (keyboard animation) and off (rotation / screen changes). */
    static final long ON_DELAY_MS = 250;
    static final long OFF_DELAY_MS = 400;
    /** Never dim below this, whatever the system reports. */
    static final float MIN_ALPHA = 0.3f;

    static final class Decision {
        /** false = FLAG_NOT_TOUCHABLE on her window. */
        final boolean touchable;
        /** Her window opacity (lp.alpha). */
        final float alpha;
        /** false = keep the speech bubble hidden (it would raise the combined opacity). */
        final boolean bubbleAllowed;
        /** true = a press/drag was in progress and must be cancelled in the engine. */
        final boolean cancelTouch;

        Decision(boolean touchable, float alpha, boolean bubbleAllowed, boolean cancelTouch) {
            this.touchable = touchable;
            this.alpha = alpha;
            this.bubbleAllowed = bubbleAllowed;
            this.cancelTouch = cancelTouch;
        }

        boolean sameLook(Decision o) {
            return o != null && touchable == o.touchable && alpha == o.alpha && bubbleAllowed == o.bubbleAllowed;
        }
    }

    /**
     * @param enabled    the Setup switch
     * @param keyboard   the on-screen keyboard is up (debounced)
     * @param chatActive ChatActivity is resumed
     * @param sdk        Build.VERSION.SDK_INT
     * @param overOwnApp one of Lillith's own screens is in front (not in multi-window)
     * @param maxOpacity the system maximum obscuring opacity for touch (API 31+), else ignored
     * @param touching   a press or drag on her is in progress
     */
    static Decision decide(boolean enabled, boolean keyboard, boolean chatActive, int sdk,
                           boolean overOwnApp, float maxOpacity, boolean touching) {
        boolean active = enabled && (keyboard || chatActive);
        if (!active) return new Decision(true, 1f, true, false);
        float alpha = 1f;
        boolean bubble = true;
        if (sdk >= 31 && !overOwnApp) {
            float max = maxOpacity;
            if (!(max > 0f) || max > 1f) max = 0.8f; // unknown: platform default
            alpha = Math.max(MIN_ALPHA, Math.min(1f, max));
            bubble = false;
        }
        return new Decision(false, alpha, bubble, touching);
    }

    /** Keyboard up from an ime() inset report. */
    static boolean imeVisible(boolean visible, int imeBottomPx, int minPx) {
        return imeBottomPx >= minPx;
    }

    /**
     * Keyboard up from a height change (fallback): the sensor window (or its visible frame) is
     * shorter than the tallest height seen in this orientation by more than a keyboard's height.
     */
    static boolean heightSuggestsKeyboard(int heightNow, int heightMax, int screenHeightPx) {
        if (heightNow <= 0 || heightMax <= 0 || screenHeightPx <= 0) return false;
        int drop = heightMax - heightNow;
        return drop > Math.max(screenHeightPx * 15 / 100, 1);
    }
}
