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

    int batteryLowPercent = SystemStatus.BATTERY_LOW_PERCENT;
    int batteryRearmPercent = SystemStatus.BATTERY_REARM_PERCENT;
    int thermalFire = SystemStatus.THERMAL_FIRE;
    int thermalRearm = SystemStatus.THERMAL_REARM;
    long cooldownMs = SystemStatus.EVENT_COOLDOWN_MS;

    /**
     * Returns a clip to play at {@code nowMs} (monotonic), or {@code null}.
     * At most one clip per step; thermal (more urgent) wins if both edge.
     * The other event stays armed and may fire on the next sample.
     */
    String step(SystemStatus s, long nowMs) {
        boolean heat = thermalEdge(s, nowMs);
        boolean bat = batteryEdge(s, nowMs);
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
        return null;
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
