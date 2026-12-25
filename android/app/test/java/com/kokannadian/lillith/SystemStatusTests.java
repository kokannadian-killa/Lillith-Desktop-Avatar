package com.kokannadian.lillith;

/**
 * JVM unit tests for the system-status snapshot text and the pose-reaction
 * mapper (hysteresis + cooldown). No device, no Android SDK, no network.
 *
 *   android/sysstatus-tests.sh
 */
public final class SystemStatusTests {
    private static int fails = 0;

    public static void main(String[] args) {
        chatContext();
        batteryLowOncePerDischarge();
        batteryRearmsOnChargeOrPercent();
        batteryCooldown();
        thermalHysteresisAndCooldown();
        thermalWinsWhenBothEdge();
        calmDoesNotForceIdle();
        unknownFieldsAreIgnored();
        askMatchesAndRateLimits();
        chargingFiresOnPlugInOnly();
        chargingSilentAtStartupAndUnknown();
        quietWhileAsleepOrHushedDropsAndConsumes();
        if (fails != 0) {
            System.err.println(fails + " FAILED");
            System.exit(1);
        }
        System.out.println("ok");
    }

    private static void chatContext() {
        eq("battery only",
                "Current phone status (read on this device only, never sent anywhere): battery 14% discharging. thermal unknown.",
                new SystemStatus(14, false, null).chatContext());
        eq("charging",
                "Current phone status (read on this device only, never sent anywhere): battery 80% charging. thermal unknown.",
                new SystemStatus(80, true, null).chatContext());
        eq("both",
                "Current phone status (read on this device only, never sent anywhere): battery 14% discharging. thermal severe.",
                new SystemStatus(14, false, 3).chatContext());
        eq("thermal only",
                "Current phone status (read on this device only, never sent anywhere): battery unknown. thermal none.",
                new SystemStatus(null, null, 0).chatContext());
        eq("API<29 thermal unknown",
                "Current phone status (read on this device only, never sent anywhere): battery 50% charging. thermal unknown.",
                new SystemStatus(50, true, null).chatContext());
        eq("all unknown",
                "Current phone status (read on this device only, never sent anywhere): battery unknown. thermal unknown.",
                new SystemStatus(null, null, null).chatContext());
        eq("overheat clip", "idle_tease_fan_flustered", SystemStatus.CLIP_OVERHEAT);
        eq("label 4", "critical", SystemStatus.thermalLabel(4));
        eq("label 6", "shutdown", SystemStatus.thermalLabel(6));
    }

    private static void batteryLowOncePerDischarge() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("high", null, r.step(bat(40, false), 0));
        eq("fires at 15", SystemStatus.CLIP_BATTERY_LOW, r.step(bat(15, false), 1));
        eq("stays quiet while low", null, r.step(bat(12, false), 2));
        eq("quiet while charging", null, r.step(bat(12, true), 3));
        eq("fires again after unplug", SystemStatus.CLIP_BATTERY_LOW, r.step(bat(12, false), 4));
        eq("no battery ignored", null, r.step(new SystemStatus(null, null, null), 5));
    }

    private static void batteryRearmsOnChargeOrPercent() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("first low", SystemStatus.CLIP_BATTERY_LOW, r.step(bat(10, false), 0));
        // Still discharging, mid band (16–19): not re-armed.
        eq("hysteresis band", null, r.step(bat(18, false), 1));
        eq("still not re-armed", null, r.step(bat(10, false), 2));
        // Recover to 20% while discharging re-arms; no event at 20.
        eq("rearm at 20", null, r.step(bat(20, false), 3));
        eq("fires after rearm", SystemStatus.CLIP_BATTERY_LOW, r.step(bat(15, false), 4));
    }

    private static void batteryCooldown() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 20_000;
        eq("first", SystemStatus.CLIP_BATTERY_LOW, r.step(bat(10, false), 0));
        r.step(bat(10, true), 1_000); // re-arm
        eq("cooldown", null, r.step(bat(10, false), 5_000));
        eq("after cooldown", SystemStatus.CLIP_BATTERY_LOW, r.step(bat(10, false), 20_000));
    }

    private static void thermalHysteresisAndCooldown() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 20_000;
        eq("none", null, r.step(heat(0), 0));
        eq("moderate band", null, r.step(heat(2), 1));
        eq("severe fires", SystemStatus.CLIP_OVERHEAT, r.step(heat(3), 2));
        eq("critical still armed-off", null, r.step(heat(4), 3));
        eq("moderate does not rearm", null, r.step(heat(2), 4));
        eq("still off", null, r.step(heat(3), 5));
        eq("light rearms, no fire", null, r.step(heat(1), 6));
        eq("cooldown holds", null, r.step(heat(3), 7));
        eq("after cooldown", SystemStatus.CLIP_OVERHEAT, r.step(heat(3), 20_002));
    }

    private static void thermalWinsWhenBothEdge() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("thermal first", SystemStatus.CLIP_OVERHEAT,
                r.step(new SystemStatus(10, false, 3), 0));
        eq("battery next sample", SystemStatus.CLIP_BATTERY_LOW,
                r.step(new SystemStatus(10, false, 3), 1));
    }

    private static void calmDoesNotForceIdle() {
        SystemStatusReactor r = new SystemStatusReactor();
        eq("calm", null, r.step(new SystemStatus(80, true, 0), 0));
        eq("still calm", null, r.step(new SystemStatus(80, false, 1), 2_000));
    }

    private static void unknownFieldsAreIgnored() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("unknown charge does not fire low", null, r.step(new SystemStatus(5, null, null), 0));
        eq("unknown thermal ignored", null, r.step(new SystemStatus(80, false, null), 1));
    }

    private static void askMatchesAndRateLimits() {
        eq("how's my system", true, SystemStatusAsk.matches("Hey, how's my system doing?"));
        eq("battery check", true, SystemStatusAsk.matches("check my battery"));
        eq("diagnostics", true, SystemStatusAsk.matches("run diagnostics"));
        eq("phone hot?", true, SystemStatusAsk.matches("is my phone overheating?"));
        eq("chitchat", false, SystemStatusAsk.matches("tell me a story"));
        eq("how are you", false, SystemStatusAsk.matches("how are you today"));
        eq("null", false, SystemStatusAsk.matches(null));
        SystemStatusAsk a = new SystemStatusAsk();
        eq("first ask plays", SystemStatus.CLIP_DIAGNOSTICS, a.clipFor("how's my system", 0));
        eq("rate limited", null, a.clipFor("how's my system", 5_000));
        eq("non-match", null, a.clipFor("hello", 60_000));
        eq("after cooldown", SystemStatus.CLIP_DIAGNOSTICS, a.clipFor("system status", 30_000));
    }

    private static void chargingFiresOnPlugInOnly() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("startup on battery", null, r.step(bat(50, false), 0));
        eq("plugged, debounce", null, r.step(bat(50, true), 2_000));
        eq("still debouncing", null, r.step(bat(50, true), 4_000));
        eq("plug-in fires", SystemStatus.CLIP_CHARGING, r.step(bat(50, true), 6_000));
        eq("stays charging", null, r.step(bat(51, true), 8_000));
        r.step(bat(51, false), 10_000);
        eq("unplugged held", null, r.step(bat(51, false), 14_000));
        eq("flap start", null, r.step(bat(51, true), 16_000));
        eq("flap end", null, r.step(bat(51, false), 18_000));
        eq("still unplugged", null, r.step(bat(51, false), 24_000));
        eq("unknown ignored", null, r.step(new SystemStatus(51, null, null), 26_000));
        eq("replug debounce", null, r.step(bat(51, true), 28_000));
        eq("replug fires", SystemStatus.CLIP_CHARGING, r.step(bat(51, true), 32_000));
    }

    private static void chargingSilentAtStartupAndUnknown() {
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("unknown first", null, r.step(new SystemStatus(null, null, null), 0));
        eq("charging baseline", null, r.step(bat(80, true), 2_000));
        eq("still charging", null, r.step(bat(80, true), 10_000));
        SystemStatusReactor c = new SystemStatusReactor();
        c.cooldownMs = 20_000;
        eq("low battery at startup, no charging clip", SystemStatus.CLIP_BATTERY_LOW, c.step(bat(10, false), 0));
    }

    private static void quietWhileAsleepOrHushedDropsAndConsumes() {
        eq("awake and not hushed", false, SystemStatusReactor.quiet(false, false));
        eq("asleep", true, SystemStatusReactor.quiet(true, false));
        eq("hushed", true, SystemStatusReactor.quiet(false, true));
        SystemStatusReactor r = new SystemStatusReactor();
        r.cooldownMs = 0;
        eq("low while asleep dropped", null, r.step(bat(10, false), 0, true, false));
        eq("dropped edge is consumed", null, r.step(bat(10, false), 2_000, false, false));
        SystemStatusReactor h = new SystemStatusReactor();
        h.cooldownMs = 0;
        h.step(heat(0), 0, false, false);
        eq("overheat while hushed dropped", null, h.step(heat(3), 2_000, false, true));
        eq("overheat not replayed later", null, h.step(heat(3), 4_000, false, false));
        SystemStatusReactor c = new SystemStatusReactor();
        c.cooldownMs = 0;
        c.step(bat(50, false), 0, false, false);
        c.step(bat(50, true), 2_000, true, false);
        eq("plug-in while asleep dropped", null, c.step(bat(50, true), 6_000, true, false));
        eq("plug-in not replayed later", null, c.step(bat(50, true), 8_000, false, false));
        SystemStatusReactor ok = new SystemStatusReactor();
        ok.cooldownMs = 0;
        eq("awake low still plays", SystemStatus.CLIP_BATTERY_LOW, ok.step(bat(10, false), 0, false, false));
    }

    private static SystemStatus bat(int pct, boolean charging) {
        return new SystemStatus(pct, charging, null);
    }

    private static SystemStatus heat(int t) {
        return new SystemStatus(80, false, t);
    }

    private static void eq(String name, Object want, Object got) {
        if (want == null ? got == null : want.equals(got)) {
            System.out.println("  ok  " + name);
            return;
        }
        fails++;
        System.err.println("  FAIL " + name + ": want " + want + " got " + got);
    }
}
