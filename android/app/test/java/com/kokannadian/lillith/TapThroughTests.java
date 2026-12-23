package com.kokannadian.lillith;

/** Host JVM tests for the tap-through state logic. */
public final class TapThroughTests {
    static int pass, fail;

    static void check(boolean ok, String name) {
        if (ok) pass++;
        else { fail++; System.out.println("FAIL " + name); }
    }

    public static void main(String[] a) {
        TapThroughPolicy.Decision d;
        d = TapThroughPolicy.decide(true, false, false, 34, false, 0.8f, false);
        check(d.touchable && d.alpha == 1f && d.bubbleAllowed && !d.cancelTouch, "idle: normal");
        d = TapThroughPolicy.decide(false, true, true, 34, false, 0.8f, true);
        check(d.touchable && d.alpha == 1f && d.bubbleAllowed && !d.cancelTouch, "switch off: normal even with keyboard+chat");

        d = TapThroughPolicy.decide(true, true, false, 34, false, 0.8f, false);
        check(!d.touchable && d.alpha == 0.8f && !d.bubbleAllowed, "keyboard over another app, API 34: pass, dimmed, bubble hidden");
        d = TapThroughPolicy.decide(true, true, false, 34, false, 0.8f, true);
        check(!d.touchable && d.cancelTouch, "press in progress is cancelled");
        d = TapThroughPolicy.decide(true, true, false, 31, false, 0.7f, false);
        check(d.alpha == 0.7f, "uses system maximum opacity");
        d = TapThroughPolicy.decide(true, true, false, 31, false, 0f, false);
        check(d.alpha == 0.8f, "unknown maximum falls back to 0.8");
        d = TapThroughPolicy.decide(true, true, false, 31, false, 0.05f, false);
        check(d.alpha == TapThroughPolicy.MIN_ALPHA, "never dimmed below the floor");
        d = TapThroughPolicy.decide(true, true, false, 30, false, 0.8f, false);
        check(!d.touchable && d.alpha == 1f && d.bubbleAllowed, "before API 31: pass, no dimming");
        d = TapThroughPolicy.decide(true, true, false, 34, true, 0.8f, false);
        check(!d.touchable && d.alpha == 1f && d.bubbleAllowed, "keyboard in our own app: fully opaque");

        d = TapThroughPolicy.decide(true, false, true, 34, true, 0.8f, false);
        check(!d.touchable && d.alpha == 1f && d.bubbleAllowed, "chat open: pass, opaque");
        d = TapThroughPolicy.decide(true, true, true, 34, true, 0.8f, false);
        check(!d.touchable && d.alpha == 1f, "chat open with keyboard: pass, opaque");
        d = TapThroughPolicy.decide(true, false, true, 34, false, 0.8f, false);
        check(!d.touchable && d.alpha == 0.8f && !d.bubbleAllowed, "chat in split screen beside another app: dimmed");

        TapThroughPolicy.Decision on = TapThroughPolicy.decide(true, true, false, 34, false, 0.8f, false);
        TapThroughPolicy.Decision on2 = TapThroughPolicy.decide(true, true, false, 34, false, 0.8f, true);
        check(on.sameLook(on2), "same look ignores cancel flag");
        check(!on.sameLook(TapThroughPolicy.decide(true, false, false, 34, false, 0.8f, false)), "different look");
        check(TapThroughPolicy.ON_DELAY_MS > 0 && TapThroughPolicy.OFF_DELAY_MS >= TapThroughPolicy.ON_DELAY_MS, "debounce delays set");

        // keyboard detection helpers
        check(TapThroughPolicy.imeVisible(true, 800, 100), "ime inset = keyboard");
        check(!TapThroughPolicy.imeVisible(false, 0, 100), "no ime inset");
        check(!TapThroughPolicy.imeVisible(true, 40, 100), "small inset (nav bar) is not a keyboard");
        check(TapThroughPolicy.heightSuggestsKeyboard(1400, 2200, 2200), "big height drop = keyboard");
        check(!TapThroughPolicy.heightSuggestsKeyboard(2100, 2200, 2200), "small height drop = no keyboard");
        check(!TapThroughPolicy.heightSuggestsKeyboard(2200, 2200, 2200), "no drop");
        check(!TapThroughPolicy.heightSuggestsKeyboard(0, 2200, 2200), "not laid out yet");

        // activity tracking
        TapThroughTracker t = new TapThroughTracker();
        Object chat1 = new Object(), chat2 = new Object(), menu = new Object(), setup = new Object();
        check(!t.chatActive() && !t.overOwnApp(), "nothing resumed");
        t.resumed(chat1, true, false);
        check(t.chatActive() && t.overOwnApp(), "chat resumed");
        t.resumed(chat2, true, false); // rotation: new instance resumes first
        t.paused(chat1);
        check(t.chatActive(), "rotation keeps chat active");
        t.paused(chat2);
        t.resumed(menu, false, false);
        check(!t.chatActive() && t.overOwnApp(), "menu opened from chat: chat not active, still our app");
        t.paused(menu);
        check(!t.chatActive() && !t.overOwnApp(), "left our app");
        t.resumed(setup, false, true);
        check(!t.overOwnApp(), "our screen in split screen is not 'over own app'");
        t.resumed(chat1, true, false);
        t.paused(chat1); // crash / kill path reports pause or destroy
        check(!t.chatActive(), "chat gone");

        System.out.println("tap-through tests: " + pass + " passed, " + fail + " failed");
        if (fail > 0) System.exit(1);
    }
}
