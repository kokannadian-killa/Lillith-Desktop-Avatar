package com.kokannadian.lillith;

import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.media.MediaMetadataRetriever;
import android.net.Uri;
import android.os.Build;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/**
 * Phone clip creator: turns a video picked with the system file picker into clip frames,
 * using Android's own decoder (MediaMetadataRetriever). No permission and no network.
 *
 * Privacy: the picked video is copied to a private temporary file with a random name (the
 * original file name, path and URI are never read into anything saved, logged or shown),
 * decoded from that copy, and the copy is deleted afterwards, also on error or cancel.
 * Only decoded pixels are kept, so container metadata (location, device, dates, titles)
 * is never carried into the clip.
 */
final class ClipCreatorVideo {
    static final String TEMP_PREFIX = "clipup_";

    private ClipCreatorVideo() {}

    /** Set by the caller to stop a running import. */
    interface Cancel {
        boolean cancelled();
        void progress(int done, int total);
    }

    static final class Cancelled extends IOException {
        Cancelled() { super("cancelled"); }
    }

    static final class Result {
        final List<Bitmap> frames = new ArrayList<>();
        String background = "kept";
        int decoded;
    }

    static File tempDir(Context c) {
        File d = new File(c.getCacheDir(), "clip-creator-tmp");
        if (!d.isDirectory()) d.mkdirs();
        return d;
    }

    /** Deletes leftover temporary copies (for example after the app was killed mid-import). */
    static void cleanTemp(Context c) {
        File[] fs = tempDir(c).listFiles();
        if (fs != null) for (File f : fs) if (f.getName().startsWith(TEMP_PREFIX)) f.delete();
    }

    /** Copies the picked video into a private temp file, stopping past the size limit. */
    static File copyToTemp(Context c, Uri uri, Cancel cancel) throws IOException {
        File tmp = File.createTempFile(TEMP_PREFIX, ".bin", tempDir(c));
        long total = 0;
        try (InputStream in = c.getContentResolver().openInputStream(uri);
             OutputStream out = new FileOutputStream(tmp)) {
            if (in == null) throw new IOException("can't open the picked video");
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                if (cancel.cancelled()) throw new Cancelled();
                total += n;
                if (total > ClipCreatorUpload.MAX_BYTES) {
                    throw new IOException("That video is larger than " + (ClipCreatorUpload.MAX_BYTES / (1024 * 1024)) + " MB.");
                }
                out.write(buf, 0, n);
            }
        } catch (IOException | RuntimeException | OutOfMemoryError e) {
            tmp.delete();
            throw e;
        }
        if (total == 0) { tmp.delete(); throw new IOException("That file is empty."); }
        return tmp;
    }

    /** Size reported by the picker, or -1 when unknown (the copy still enforces the limit). */
    static long reportedSize(ContentResolver cr, Uri uri) {
        try (Cursor cur = cr.query(uri, new String[] {android.provider.OpenableColumns.SIZE}, null, null, null)) {
            if (cur != null && cur.moveToFirst() && !cur.isNull(0)) return cur.getLong(0);
        } catch (RuntimeException ignored) { }
        return -1;
    }

    private static long metaLong(MediaMetadataRetriever r, int key, long def) {
        try {
            String v = r.extractMetadata(key);
            return v == null ? def : Long.parseLong(v.trim());
        } catch (RuntimeException e) { return def; }
    }

    /** Decodes evenly spaced frames and puts each on the 400x400 clip canvas. */
    static Result decode(File tmp, int bgMode, Cancel cancel) throws IOException {
        Result res = new Result();
        MediaMetadataRetriever r = new MediaMetadataRetriever();
        ParcelFileDescriptor pfd = null;
        try {
            pfd = ParcelFileDescriptor.open(tmp, ParcelFileDescriptor.MODE_READ_ONLY);
            r.setDataSource(pfd.getFileDescriptor());
            long dur = metaLong(r, MediaMetadataRetriever.METADATA_KEY_DURATION, -1);
            int w = (int) metaLong(r, MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH, 0);
            int h = (int) metaLong(r, MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT, 0);
            int rot = (int) metaLong(r, MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION, 0);
            String mime = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_MIMETYPE);
            if (mime != null && !mime.startsWith("video/")) throw new IOException("That file isn't a video the phone can read.");
            if (dur <= 0 || w <= 0 || h <= 0) throw new IOException("That video couldn't be read.");
            String bad = ClipCreatorUpload.limitProblem(tmp.length(), dur, w, h);
            if (bad != null) throw new IOException(bad);
            if (rot == 90 || rot == 270) { int t = w; w = h; h = t; }
            int[] ds = ClipCreatorUpload.decodeSize(w, h);
            int count = ClipCreatorUpload.frameCount(dur);
            long[] times = ClipCreatorUpload.sampleTimesUs(dur, count);
            int notApplied = 0;
            String applied = null;
            for (int i = 0; i < times.length; i++) {
                if (cancel.cancelled()) throw new Cancelled();
                Bitmap raw = frameAt(r, times[i], ds[0], ds[1]);
                if (raw == null) continue;
                if (Math.max(raw.getWidth(), raw.getHeight()) > ClipCreatorUpload.MAX_DECODE_SIDE) {
                    int[] small = ClipCreatorUpload.decodeSize(raw.getWidth(), raw.getHeight());
                    Bitmap scaled = Bitmap.createScaledBitmap(raw, small[0], small[1], true);
                    if (scaled != raw) raw.recycle();
                    raw = scaled;
                }
                Bitmap argb = raw.getConfig() == Bitmap.Config.ARGB_8888 && raw.isMutable() ? raw : raw.copy(Bitmap.Config.ARGB_8888, true);
                if (argb != raw) raw.recycle();
                if (argb == null) throw new IOException("couldn't read a frame");
                int fw = argb.getWidth(), fh = argb.getHeight();
                int[] px = new int[fw * fh];
                argb.getPixels(px, 0, fw, 0, 0, fw, fh);
                String what = ClipCreatorUpload.applyBackground(px, fw, fh, bgMode);
                if (what.startsWith("not ") || what.equals("no transparency")) notApplied++;
                else applied = what;
                argb.setPixels(px, 0, fw, 0, 0, fw, fh);
                res.frames.add(onCanvas(argb));
                argb.recycle();
                res.decoded++;
                cancel.progress(i + 1, times.length);
            }
            if (res.frames.isEmpty()) throw new IOException("No frames could be read from that video.");
            if (bgMode == ClipCreatorUpload.BG_KEEP) res.background = "kept";
            else if (notApplied == 0) res.background = applied == null ? "kept" : applied;
            else if (notApplied == res.decoded) res.background = bgMode == ClipCreatorUpload.BG_ALPHA ? "no transparency"
                    : bgMode == ClipCreatorUpload.BG_GREEN ? "not green" : "not plain";
            else res.background = "partly";
            return res;
        } catch (IOException e) {
            recycle(res.frames);
            throw e;
        } catch (RuntimeException | OutOfMemoryError e) {
            recycle(res.frames);
            throw new IOException(e instanceof OutOfMemoryError ? "not enough memory for that video" : "That video couldn't be read.");
        } finally {
            try { r.release(); } catch (Exception ignored) { }
            if (pfd != null) try { pfd.close(); } catch (IOException ignored) { }
        }
    }

    private static Bitmap frameAt(MediaMetadataRetriever r, long timeUs, int w, int h) {
        if (Build.VERSION.SDK_INT >= 27) {
            return r.getScaledFrameAtTime(timeUs, MediaMetadataRetriever.OPTION_CLOSEST, w, h);
        }
        return r.getFrameAtTime(timeUs, MediaMetadataRetriever.OPTION_CLOSEST);
    }

    /** Fits a frame onto a transparent 400x400 canvas, bottom on the baseline. */
    static Bitmap onCanvas(Bitmap f) {
        int[] rc = ClipCreatorUpload.fitRect(f.getWidth(), f.getHeight());
        Bitmap out = Bitmap.createBitmap(ClipCreatorUpload.CANVAS, ClipCreatorUpload.CANVAS, Bitmap.Config.ARGB_8888);
        out.eraseColor(0);
        Canvas c = new Canvas(out);
        c.drawBitmap(f, null, new Rect(rc[0], rc[1], rc[0] + rc[2], rc[1] + rc[3]), new Paint(Paint.FILTER_BITMAP_FLAG));
        return out;
    }

    static void recycle(List<Bitmap> bs) {
        for (Bitmap b : bs) if (b != null && !b.isRecycled()) b.recycle();
        bs.clear();
    }
}
