package com.kokannadian.lillith;

/**
 * One read-only snapshot of the phone: battery percent, charging, and
 * PowerManager thermal status. Nothing here leaves the device (no network,
 * no telemetry).
 */
final class SystemStatus {
    /** Battery 0–100, or {@code null} if unknown. */
    final Integer batteryPercent;
    /** {@code true} on AC / charging / full, {@code false} discharging, else {@code null}. */
    final Boolean charging;
    /**
     * PowerManager thermal status ({@code 0=none} … {@code 6=shutdown}), or
     * {@code null} when the platform does not report it (API &lt; 29).
     */
    final Integer thermalStatus;

    /** Fire {@code event_battery_low} at or below this while discharging. */
    static final int BATTERY_LOW_PERCENT = 15;
    /** Re-arm battery.low at or above this, or as soon as charging. */
    static final int BATTERY_REARM_PERCENT = 20;
    /** Fire the heat reaction at or above this ({@code THERMAL_STATUS_SEVERE}). */
    static final int THERMAL_FIRE = 3;
    /** Re-arm heat once at or below this ({@code THERMAL_STATUS_LIGHT}). */
    static final int THERMAL_REARM = 1;
    /** Minimum milliseconds between two emissions of the same reaction. */
    static final long EVENT_COOLDOWN_MS = 20_000L;
    /** A charging change counts only after it held this long (desktop {@code net_debounce_s}). */
    static final long CHARGE_DEBOUNCE_MS = 4_000L;
    /** How often the overlay samples (matches desktop {@code [monitor] poll_s}). */
    static final long POLL_MS = 2_000L;

    /** Existing clip for low battery ({@code assets/generated/manifest.toml}). */
    static final String CLIP_BATTERY_LOW = "event_battery_low";
    /** No dedicated overheated clip exists; the lead picked this existing one. */
    static final String CLIP_OVERHEAT = "idle_tease_fan_flustered";
    /** Charger plugged in: she waves beside a plug icon (existing clip, same as desktop). */
    static final String CLIP_CHARGING = "event_usb_added";
    /** Played when Ko asks how the system is doing (see {@link SystemStatusAsk}). */
    static final String CLIP_DIAGNOSTICS = "event_diagnostics";

    SystemStatus(Integer batteryPercent, Boolean charging, Integer thermalStatus) {
        this.batteryPercent = batteryPercent;
        this.charging = charging;
        this.thermalStatus = thermalStatus;
    }

    /**
     * A short block to append to the on-device chat system prompt. Fields the
     * platform does not report (thermal on API &lt; 29) read as "unknown".
     */
    String chatContext() {
        return "Current phone status (read on this device only, never sent anywhere): "
                + batteryLine() + ". " + thermalLine() + ".";
    }

    private String batteryLine() {
        if (batteryPercent == null) return "battery unknown";
        String state = charging == null ? "" : charging ? " charging" : " discharging";
        return "battery " + batteryPercent + "%" + state;
    }

    private String thermalLine() {
        if (thermalStatus == null) return "thermal unknown";
        return "thermal " + thermalLabel(thermalStatus);
    }

    static String thermalLabel(int status) {
        switch (status) {
            case 0: return "none";
            case 1: return "light";
            case 2: return "moderate";
            case 3: return "severe";
            case 4: return "critical";
            case 5: return "emergency";
            case 6: return "shutdown";
            default: return Integer.toString(status);
        }
    }
}
