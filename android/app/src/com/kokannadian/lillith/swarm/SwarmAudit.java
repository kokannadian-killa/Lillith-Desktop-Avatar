package com.kokannadian.lillith.swarm;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Local audit log ({@code swarm/audit.log}, one line per event). Fail closed: if the line can't be
 * written and synced, {@link #log} returns false and the caller must not do the action.
 */
class SwarmAudit {
    static final long MAX_BYTES = 512 * 1024;
    private final File file;

    SwarmAudit(File file) {
        this.file = file;
    }

    File file() {
        return file;
    }

    /** Appends "time EVENT detail". Never throws; false means the line is not on disk. */
    synchronized boolean log(String event, String detail) {
        try {
            File dir = file.getParentFile();
            if (dir != null && !dir.isDirectory() && !dir.mkdirs()) return false;
            if (file.exists() && file.length() > MAX_BYTES) {
                // Keep the log bounded: move the old one aside (one generation).
                File old = new File(dir, file.getName() + ".1");
                if (old.exists() && !old.delete()) return false;
                if (!file.renameTo(old)) return false;
            }
            String d = detail == null ? "" : detail.replaceAll("[\\r\\n]", " ");
            if (d.length() > 400) d = d.substring(0, 400) + "...";
            String when = new SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ssZ", Locale.US).format(new Date());
            byte[] line = (when + " SWARM " + event + (d.isEmpty() ? "" : " " + d) + "\n").getBytes(StandardCharsets.UTF_8);
            try (FileOutputStream out = new FileOutputStream(file, true)) {
                out.write(line);
                out.flush();
                out.getFD().sync();
            }
            return true;
        } catch (IOException | RuntimeException e) {
            return false;
        }
    }

    synchronized String tail(int maxChars) {
        try {
            if (!file.isFile()) return "";
            byte[] b = java.nio.file.Files.readAllBytes(file.toPath());
            String s = new String(b, StandardCharsets.UTF_8);
            return s.length() > maxChars ? s.substring(s.length() - maxChars) : s;
        } catch (IOException e) {
            return "(audit log unreadable)";
        }
    }
}
