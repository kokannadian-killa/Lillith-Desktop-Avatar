package com.kokannadian.lillith;

/**
 * Maps {@link SystemStatus} snapshots to existing reaction clips, with the
 * same hysteresis and per-event cooldown the desktop monitor uses
 * ({@code lillith-sense} {@code battery.low}, plus a thermal analogue).
 * Pure decision layer: snapshots in, a clip name or {@code null} out.
 * Tests drive it with a fake clock. When nothing is wrong she stays on
 * her existing idle base (this mapper never forces an idle clip).
 */
final class SystemStatusReactor {
    private boolean batteryArmed = true;
    private boolean thermalArmed = true;
    private long lastBatteryMs = Long.MIN_VALUE / 2;
    private long lastThermalMs = Long.MIN_VALUE / 2;
    private long lastChargingMs = Long.MIN_VALUE / 2;
    /** Debounced power link: {@code true} charging, {@code false} discharging, {@code null} no known reading yet. */
    private Boolean chargeStable = null;
    private Boolean chargePending = null;
    private long chargePendingSinceMs = 0;

    int batteryLowPercent = SystemStatus.BATTERY_LOW_PERCENT;
    int batteryRearmPercent = SystemStatus.BATTERY_REARM_PERCENT;
    int thermalFire = SystemStatus.THERMAL_FIRE;
    int thermalRearm = SystemStatus.THERMAL_REARM;
    long cooldownMs = SystemStatus.EVENT_COOLDOWN_MS;
    long chargeDebounceMs = SystemStatus.CHARGE_DEBOUNCE_MS;

    /**
     * Returns a clip to play at {@code nowMs} (monotonic), or {@code null}.
     * At most one clip per step; thermal (more urgent) wins if both edge.
     * The other event stays armed and may fire on the next sample.
     */
    String step(SystemStatus s, long nowMs) {
        boolean heat = thermalEdge(s, nowMs);
        boolean bat = batteryEdge(s, nowMs);
        boolean plugged = chargingEdge(s, nowMs);
        if (heat) {
            lastThermalMs = nowMs;
            thermalArmed = false;
            return SystemStatus.CLIP_OVERHEAT;
        }
        if (bat) {
            lastBatteryMs = nowMs;
            batteryArmed = false;
            return SystemStatus.CLIP_BATTERY_LOW;
        }
        if (plugged) {
            lastChargingMs = nowMs;
            return SystemStatus.CLIP_CHARGING;
        }
        return null;
    }

    /**
     * Like {@link #step(SystemStatus, long)}, but quiet while she is asleep or
     * during the safeword hush: the reaction is dropped, never kept to play
     * later, because the edges are still consumed by the step itself.
     * `asleep` and `hushed` must come from the app's real state.
     */
    String step(SystemStatus s, long nowMs, boolean asleep, boolean hushed) {
        String clip = step(s, nowMs);
        return quiet(asleep, hushed) ? null : clip;
    }

    /** Status reactions stay quiet while she sleeps or after the safeword. */
    static boolean quiet(boolean asleep, boolean hushed) {
        return asleep || hushed;
    }

    private boolean batteryEdge(SystemStatus s, long nowMs) {
        if (s.batteryPercent == null) return false;
        int pct = s.batteryPercent;
        if (Boolean.TRUE.equals(s.charging) || pct >= batteryRearmPercent) {
            batteryArmed = true;
        }
        boolean discharging = Boolean.FALSE.equals(s.charging);
        return batteryArmed
                && discharging
                && pct <= batteryLowPercent
                && nowMs - lastBatteryMs >= cooldownMs;
    }

    /**
     * Charger plugged in: discharging → charging, held {@link #chargeDebounceMs}.
     * The first known reading is a silent baseline; unknown readings are skipped.
     */
    private boolean chargingEdge(SystemStatus s, long nowMs) {
        if (s.charging == null) return false;
        boolean v = s.charging;
        if (chargeStable == null) {
            chargeStable = v;
            return false;
        }
        if (v == chargeStable) {
            chargePending = null;
            return false;
        }
        if (chargePending == null || chargePending != v) {
            chargePending = v;
            chargePendingSinceMs = nowMs;
        }
        if (nowMs - chargePendingSinceMs < chargeDebounceMs) return false;
        boolean pluggedIn = v;
        if (pluggedIn && nowMs - lastChargingMs < cooldownMs) {
            return false; // still pending; fires once the cooldown ends if still plugged
        }
        chargeStable = v;
        chargePending = null;
        return pluggedIn;
    }

    private boolean thermalEdge(SystemStatus s, long nowMs) {
        if (s.thermalStatus == null) return false;
        int t = s.thermalStatus;
        if (t <= thermalRearm) {
            thermalArmed = true;
        }
        return thermalArmed
                && t >= thermalFire
                && nowMs - lastThermalMs >= cooldownMs;
    }
}
