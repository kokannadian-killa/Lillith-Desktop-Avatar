package com.kokannadian.lillith;

import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.BatteryManager;
import android.os.Build;
import android.os.PowerManager;

/**
 * Reads {@link SystemStatus} from the platform (sticky
 * {@link Intent#ACTION_BATTERY_CHANGED} and, on API 29+,
 * {@link PowerManager#getCurrentThermalStatus()}). Read-only, on-device only.
 */
final class SystemStatusReader {
    private SystemStatusReader() {}

    static SystemStatus read(Context c) {
        Integer pct = null;
        Boolean charging = null;
        Intent bat = c.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (bat != null) {
            int level = bat.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
            int scale = bat.getIntExtra(BatteryManager.EXTRA_SCALE, 0);
            if (level >= 0 && scale > 0) {
                pct = Math.round(level * 100f / scale);
            }
            int status = bat.getIntExtra(BatteryManager.EXTRA_STATUS, BatteryManager.BATTERY_STATUS_UNKNOWN);
            int plugged = bat.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0);
            if (status == BatteryManager.BATTERY_STATUS_CHARGING
                    || status == BatteryManager.BATTERY_STATUS_FULL
                    || plugged != 0) {
                charging = true;
            } else if (status == BatteryManager.BATTERY_STATUS_DISCHARGING
                    || status == BatteryManager.BATTERY_STATUS_NOT_CHARGING
                    || plugged == 0) {
                charging = false;
            }
        }
        Integer thermal = null;
        if (Build.VERSION.SDK_INT >= 29) {
            PowerManager pm = c.getSystemService(PowerManager.class);
            if (pm != null) {
                thermal = pm.getCurrentThermalStatus();
            }
        }
        return new SystemStatus(pct, charging, thermal);
    }
}
