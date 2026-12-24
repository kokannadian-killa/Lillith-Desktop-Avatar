package com.kokannadian.lillith;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * Receives the result of an approved Termux command (exit code, stdout, stderr) and keeps it for
 * display on the Device access screen. Not exported: only Termux, through the PendingIntent Lillith
 * gave it, can deliver here, and only for a command id that is waiting. The output is display-only
 * data: it is never parsed for proposals and never approves anything.
 */
public final class TermuxResultReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        try {
            DeviceAccessHost.onTermuxResult(context, intent);
        } catch (RuntimeException ignored) {
            // Display only; a bad result is dropped.
        }
    }
}
