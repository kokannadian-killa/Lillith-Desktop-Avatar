package com.kokannadian.lillith;

import android.content.Context;
import android.util.Log;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Properties;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/**
 * The clips that don't fit inside the APK (an APK must stay under ~1 GB to
 * publish). android/build-apk.sh moves some tease clips into one zip on the
 * same GitHub release and writes assets/clippack/{clippack.properties,
 * files.list, pieces.list}. On first launch {@link ClipPackService} (a
 * foreground service, so it keeps going with the screen off) calls
 * {@link #download}, which fetches that zip's ~50 MiB pieces from the
 * repo's public release download URLs (HTTPS, github.com redirecting to
 * GitHub's asset CDN; no token, no API), resumes each piece with HTTP
 * Range, retries with backoff, checks every piece's SHA-256, joins them,
 * checks the whole zip, and unpacks into filesDir/generated next to the
 * bundled clips. Until then the engine simply leaves those clips out
 * (engine.rs drop_uninstalled_clips).
 *
 * A release that still publishes a single zip (pieces=0 / empty pieces.list)
 * uses the original one-file path. Piece assets are named
 * {@code <asset>.part1}, {@code <asset>.part2}, ... — the same layout
 * tools/check-release-zip.py accepts.
 *
 * The repo is public: no token, account or API call is involved, and
 * nothing is sent but plain GET requests for the release files (no
 * telemetry). This is the app's only network use; nothing else opens a
 * socket, and the chat model never touches the network.
 */
final class ClipPack {
    private static final String TAG = "lillith_clippack";
    private static final String DIR = "clippack";
    private static final String WEB = "https://github.com";
    /** Failed tries per piece without any progress before giving up this round. */
    static final int TRIES = 10;
    /** Tests only: let {@link #fetch} talk plain HTTP to 127.0.0.1 (never set in the app). */
    static volatile boolean testAllowLoopback;
    /** Socket read timeout; a stalled connection is dropped and resumed (tests shorten it). */
    static volatile int readTimeoutMs = 60_000;
    /** Generic, app-free User-Agent for every download (nothing identifies the app or the user). */
    static final String USER_AGENT = "Mozilla/5.0";

    interface Progress {
        void onProgress(String what, long done, long total);
    }

    /** One release piece of the clip-pack zip (join order = list order). */
    static final class Piece {
        final String name;
        final long size;
        final String sha256;

        Piece(String name, long size, String sha256) {
            this.name = name;
            this.size = size;
            this.sha256 = sha256;
        }
    }

    static final class Info {
        final String repo, tag, asset, sha256;
        final long size;
        final int clips, totalClips, pieces;

        Info(Properties p) throws IOException {
            repo = need(p, "repo");
            tag = need(p, "tag");
            asset = need(p, "asset");
            sha256 = need(p, "sha256").toLowerCase(Locale.US);
            size = Long.parseLong(need(p, "size"));
            clips = Integer.parseInt(need(p, "clips"));
            totalClips = Integer.parseInt(need(p, "total_clips"));
            String pn = p.getProperty("pieces");
            pieces = (pn == null || pn.trim().isEmpty()) ? 0 : Integer.parseInt(pn.trim());
            if (!repo.matches("[A-Za-z0-9._-]+/[A-Za-z0-9._-]+") || sha256.length() != 64) {
                throw new IOException("bad clippack.properties");
            }
            if (pieces < 0) throw new IOException("bad pieces count");
        }

        private static String need(Properties p, String k) throws IOException {
            String v = p.getProperty(k);
            if (v == null || v.trim().isEmpty()) throw new IOException("clippack.properties has no " + k);
            return v.trim();
        }
    }

    private ClipPack() {}

    /** The pack this APK expects, or null when every clip is inside the APK. */
    static Info info(Context c) {
        Properties p = new Properties();
        try (InputStream in = c.getAssets().open(DIR + "/clippack.properties")) {
            p.load(in);
            return new Info(p);
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    private static File stampFile(Context c) {
        return new File(c.getFilesDir(), "clippack.stamp");
    }

    /** True when this APK needs no pack, or the pack is unpacked and checked. */
    static boolean installed(Context c) {
        Info i = info(c);
        if (i == null) return true;
        if (!i.sha256.equals(readSmall(stampFile(c)))) return false;
        try {
            File root = new File(c.getFilesDir(), "generated");
            for (String rel : files(c).keySet()) {
                if (!new File(root, rel).isFile()) return false;
            }
            return true;
        } catch (IOException e) {
            return false;
        }
    }

    /** files.list: path (relative to generated/) -> sha256. */
    private static HashMap<String, String> files(Context c) throws IOException {
        HashMap<String, String> out = new HashMap<>();
        try (BufferedReader r = new BufferedReader(new InputStreamReader(
                c.getAssets().open(DIR + "/files.list"), "UTF-8"))) {
            String line;
            while ((line = r.readLine()) != null) {
                line = line.trim();
                if (line.isEmpty()) continue;
                if (line.indexOf("  ") != 64) throw new IOException("bad files.list line: " + line);
                String rel = line.substring(66);
                if (!safe(rel)) throw new IOException("bad path in files.list: " + rel);
                out.put(rel, line.substring(0, 64).toLowerCase(Locale.US));
            }
        }
        if (out.isEmpty()) throw new IOException("files.list is empty");
        return out;
    }

    /**
     * pieces.list: "<sha256>  <size>  <name>" per line, join order.
     * Empty / missing list means the release still has a single {@link Info#asset}.
     */
    static List<Piece> parsePiecesList(InputStream in) throws IOException {
        ArrayList<Piece> out = new ArrayList<>();
        try (BufferedReader r = new BufferedReader(new InputStreamReader(in, "UTF-8"))) {
            String line;
            int n = 0;
            while ((line = r.readLine()) != null) {
                line = line.trim();
                if (line.isEmpty() || line.startsWith("#")) continue;
                // sha256 (64) + two spaces + size + two spaces + name
                if (line.length() < 68 || line.indexOf("  ") != 64) {
                    throw new IOException("bad pieces.list line: " + line);
                }
                String sha = line.substring(0, 64).toLowerCase(Locale.US);
                String rest = line.substring(66);
                int sp = rest.indexOf("  ");
                if (sp < 1) throw new IOException("bad pieces.list line: " + line);
                long size = Long.parseLong(rest.substring(0, sp));
                String name = rest.substring(sp + 2).trim();
                if (size <= 0 || !pieceNameOk(name)) {
                    throw new IOException("bad piece in pieces.list: " + name);
                }
                out.add(new Piece(name, size, sha));
                n++;
            }
            if (n == 0) return Collections.emptyList();
        }
        return out;
    }

    static boolean pieceNameOk(String name) {
        // <asset>.partN — no path separators, matches check-release-zip.py
        return name != null && !name.isEmpty() && !name.contains("/") && !name.contains("\\")
                && !name.contains("..") && name.matches("[A-Za-z0-9._-]+\\.part[1-9][0-9]*");
    }

    private static List<Piece> pieces(Context c, Info i) throws IOException {
        List<Piece> list;
        try (InputStream in = c.getAssets().open(DIR + "/pieces.list")) {
            list = parsePiecesList(in);
        } catch (IOException e) {
            // Older single-file APKs have no pieces.list.
            if (i.pieces == 0) return Collections.emptyList();
            throw new IOException("pieces.list required when pieces=" + i.pieces + ": " + e.getMessage());
        }
        if (i.pieces > 0 && list.size() != i.pieces) {
            throw new IOException("pieces.list has " + list.size() + " entries, clippack.properties says "
                    + i.pieces);
        }
        if (i.pieces == 0 && !list.isEmpty()) {
            throw new IOException("pieces.list is present but clippack.properties has pieces=0");
        }
        long sum = 0;
        for (Piece p : list) sum += p.size;
        if (!list.isEmpty() && sum != i.size) {
            throw new IOException("piece sizes sum to " + sum + ", pack size is " + i.size);
        }
        return list;
    }

    /** SHA-256 of a file; used by download and tests. */
    static String fileSha256(File f, boolean[] cancel) throws IOException {
        return sha256(f, cancel);
    }

    static boolean safe(String rel) {
        if (rel.isEmpty() || rel.startsWith("/") || rel.endsWith("/") || rel.contains("..")
                || rel.contains("\\") || rel.contains("//") || !rel.matches("[A-Za-z0-9._/-]+")) {
            return false;
        }
        for (String seg : rel.split("/")) {
            if (seg.equals(".")) return false;
        }
        return true;
    }

    /**
     * Where {@code rel} goes under {@code root}, made ready to write: every
     * parent folder exists (a plain file squatting on a folder's name, e.g.
     * left by an older broken unpack, is removed), and a folder squatting on
     * the file's own name is removed. Refuses anything that would land
     * outside {@code root} (zip-slip), after resolving links.
     */
    static File prepareOut(File root, String rel) throws IOException {
        if (!safe(rel)) throw new IOException("unsafe path: " + rel);
        File out = new File(root, rel);
        String base = root.getCanonicalPath() + File.separator;
        if (!out.getCanonicalPath().startsWith(base)) throw new IOException("path escapes " + root + ": " + rel);
        if (!root.isDirectory() && !root.mkdirs() && !root.isDirectory()) {
            throw new IOException("can't create " + root);
        }
        File dir = root;
        String[] segs = rel.split("/");
        for (int k = 0; k < segs.length - 1; k++) {
            dir = new File(dir, segs[k]);
            if (dir.isFile() && !dir.delete()) throw new IOException("can't remove file in the way: " + dir);
            if (!dir.isDirectory() && !dir.mkdir() && !dir.isDirectory()) {
                throw new IOException("can't create folder " + dir);
            }
        }
        if (out.isDirectory()) deleteTree(out);
        if (out.exists()) {
            if (!out.isFile()) throw new IOException("can't replace " + out);
        }
        return out;
    }

    static void deleteTree(File f) throws IOException {
        File[] kids = f.isDirectory() ? f.listFiles() : null;
        if (kids != null) {
            for (File k : kids) deleteTree(k);
        }
        if (f.exists() && !f.delete()) throw new IOException("can't delete " + f);
    }


    /** Public download URL of one release asset (no token: the repo is public). */
    static String assetUrl(Info i, String name) {
        return WEB + "/" + i.repo + "/releases/download/" + i.tag + "/" + name;
    }

    /**
     * Blocking; call off the UI thread (ClipPackService does). {@code cancel[0]}
     * set to true stops it; verified pieces and the partial piece are kept, so
     * the next run resumes where this one stopped.
     */
    static void download(Context c, Progress p, boolean[] cancel) throws IOException {
        Info i = info(c);
        if (i == null) return;
        HashMap<String, String> want = files(c);
        List<Piece> pieceList = pieces(c, i);
        File zip = new File(c.getFilesDir(), "clippack.zip.part");
        File pieceDir = new File(c.getFilesDir(), "clippack-pieces");
        // pieces from an older build's release are dead weight: drop them before counting space
        purgeStale(pieceDir, pieceList);
        long free = c.getFilesDir().getUsableSpace();
        long have = (zip.isFile() ? zip.length() : 0) + sizeOf(pieceDir);
        long need = 2 * i.size - have + (64L << 20);
        if (free < need) {
            throw new Fatal("not enough free storage: need " + (need >> 20) + " MB, have " + (free >> 20) + " MB");
        }
        if (!(zip.isFile() && zip.length() == i.size && i.sha256.equals(sha256(zip, cancel)))) {
            if (pieceList.isEmpty()) {
                fetch(assetUrl(i, i.asset), i.size, zip, p, cancel, "Downloading her clips…");
            } else {
                downloadPieces(c, i, pieceList, zip, p, cancel);
            }
            p.onProgress("Checking the download…", 0, 1);
            String got = sha256(zip, cancel);
            if (!i.sha256.equals(got)) {
                //noinspection ResultOfMethodCallIgnored
                zip.delete();
                throw new IOException("download is corrupt (sha256 " + got + ", expected " + i.sha256 + ")");
            }
        }
        finish(c, i, zip, want, p, cancel);
    }

    /**
     * Deletes every file in {@code dir} that isn't one of {@code keep}'s pieces
     * or its {@code .partial} (stale pieces from an older release tag).
     * Returns how many files were removed.
     */
    static int purgeStale(File dir, List<Piece> keep) {
        File[] kids = dir.listFiles();
        if (kids == null) return 0;
        java.util.HashSet<String> ok = new java.util.HashSet<>();
        for (Piece p : keep) {
            ok.add(p.name);
            ok.add(p.name + ".partial");
        }
        int n = 0;
        for (File k : kids) {
            if (ok.contains(k.getName())) continue;
            if (k.isFile() && k.delete()) n++;
        }
        if (n > 0) Log.i(TAG, "removed " + n + " stale clip-pack files");
        return n;
    }

    private static long sizeOf(File dir) {
        long n = 0;
        File[] kids = dir.listFiles();
        if (kids != null) for (File k : kids) n += k.length();
        return n;
    }

    private static void finish(Context c, Info i, File zip, HashMap<String, String> want, Progress p,
            boolean[] cancel) throws IOException {
        unpack(new File(c.getFilesDir(), "generated"), zip, want, p, cancel);
        try (OutputStream os = new FileOutputStream(stampFile(c))) {
            os.write(i.sha256.getBytes("UTF-8"));
        }
        //noinspection ResultOfMethodCallIgnored
        zip.delete();
        Log.i(TAG, "clip pack installed: " + want.size() + " files, " + i.clips + " clips");
    }

    /** Download every piece (Range resume + SHA-256 each), then join into {@code zip}. */
    private static void downloadPieces(Context c, Info i, List<Piece> pieceList, File zip,
            Progress p, boolean[] cancel) throws IOException {
        File dir = new File(c.getFilesDir(), "clippack-pieces");
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("can't create " + dir);
        ArrayList<File> got = new ArrayList<>(pieceList.size());
        for (int idx = 0; idx < pieceList.size(); idx++) {
            Piece piece = pieceList.get(idx);
            String label = String.format(Locale.US, "Downloading her clips (piece %d/%d)…",
                    idx + 1, pieceList.size());
            got.add(downloadPiece(piece, assetUrl(i, piece.name), dir, p, cancel, label));
        }
        p.onProgress("Joining the clip pack…", 0, 1);
        joinFiles(got, zip, i.size, cancel);
        // pieces are only needed until the join verifies; free the space
        for (File f : got) {
            //noinspection ResultOfMethodCallIgnored
            f.delete();
        }
        //noinspection ResultOfMethodCallIgnored
        dir.delete();
    }

    /**
     * One piece into {@code dir/<name>}: skipped when already there and
     * verified, else resumed from {@code <name>.partial} and SHA-256-checked.
     * A corrupt piece is deleted and fetched again once before failing.
     */
    static File downloadPiece(Piece piece, String url, File dir, Progress p, boolean[] cancel, String label)
            throws IOException {
        File finalPiece = new File(dir, piece.name);
        if (finalPiece.isFile() && finalPiece.length() == piece.size
                && piece.sha256.equals(sha256(finalPiece, cancel))) {
            return finalPiece; // verified on a previous run
        }
        if (finalPiece.exists()) {
            //noinspection ResultOfMethodCallIgnored
            finalPiece.delete();
        }
        File part = new File(dir, piece.name + ".partial");
        for (int round = 0; ; round++) {
            fetch(url, piece.size, part, p, cancel, label);
            String gotSha = sha256(part, cancel);
            if (piece.sha256.equals(gotSha)) break;
            //noinspection ResultOfMethodCallIgnored
            part.delete();
            if (round >= 1) {
                // twice wrong in a row: the file on the release isn't the one this APK expects
                throw new Fatal("release asset changed, update the app (" + piece.name + " sha256 "
                        + gotSha + ", expected " + piece.sha256 + ")");
            }
            Log.w(TAG, piece.name + " failed its checksum; fetching it again");
        }
        if (!part.renameTo(finalPiece)) throw new IOException("can't rename " + part);
        return finalPiece;
    }

    /** Concatenate {@code parts} into {@code dest}, replacing it. */
    static void joinFiles(List<File> parts, File dest, long expectSize, boolean[] cancel)
            throws IOException {
        File tmp = new File(dest.getPath() + ".joining");
        byte[] buf = new byte[1 << 16];
        long written = 0;
        try (OutputStream os = new FileOutputStream(tmp, false)) {
            for (File part : parts) {
                try (InputStream in = new FileInputStream(part)) {
                    int n;
                    while ((n = in.read(buf)) > 0) {
                        os.write(buf, 0, n);
                        written += n;
                        if (cancel[0]) throw new IOException("cancelled");
                    }
                }
            }
        }
        if (written != expectSize) {
            //noinspection ResultOfMethodCallIgnored
            tmp.delete();
            throw new IOException("joined pack is " + written + " bytes, expected " + expectSize);
        }
        if (dest.exists() && !dest.delete()) throw new IOException("can't replace " + dest);
        if (!tmp.renameTo(dest)) throw new IOException("can't rename " + tmp);
    }

    /** Which hosts a download may touch (every redirect hop is checked). */
    interface Hosts {
        boolean allows(String host);
    }

    /** The clip pack: github.com and GitHub's release-asset CDN only. */
    static final Hosts GITHUB = h -> h.equals("github.com") || h.endsWith(".githubusercontent.com");

    /** Only HTTPS to github.com and GitHub's asset CDN (plus loopback in tests). */
    static boolean hostOk(URL u) {
        return hostOk(u, GITHUB);
    }

    /** Only HTTPS to a host {@code hosts} allows (plus plain-HTTP loopback in tests). */
    static boolean hostOk(URL u, Hosts hosts) {
        String host = u.getHost().toLowerCase(Locale.US);
        if (testAllowLoopback && "http".equals(u.getProtocol()) && "127.0.0.1".equals(host)) return true;
        return "https".equals(u.getProtocol()) && u.getUserInfo() == null && hosts.allows(host);
    }

    /**
     * GET {@code url} (public, no auth) following up to 5 redirects by hand so
     * every hop is checked by {@link #hostOk}; {@code have > 0} asks for the
     * rest with a Range header. Returns the connected final response.
     */
    private static HttpURLConnection get(String url, long have, Hosts hosts) throws IOException {
        for (int hop = 0; hop < 6; hop++) {
            URL u = new URL(url);
            if (!hostOk(u, hosts)) throw new Fatal("unexpected download host " + u.getHost());
            HttpURLConnection h = open(url);
            if (have > 0) h.setRequestProperty("Range", "bytes=" + have + "-");
            int code = h.getResponseCode();
            if (code / 100 == 3) {
                String loc = h.getHeaderField("Location");
                h.disconnect();
                if (loc == null) throw new IOException("redirect " + code + " without a link");
                url = new URL(u, loc).toString();
                continue;
            }
            return h;
        }
        throw new IOException("too many redirects");
    }

    /**
     * Downloads (resuming with HTTP Range) into {@code dest} until it holds
     * {@code size} bytes. Retries with exponential backoff; any progress
     * resets the retry budget, so a flaky connection keeps creeping forward.
     */
    static void fetch(String url, long size, File dest, Progress p, boolean[] cancel, String label)
            throws IOException {
        fetch(url, size, dest, p, cancel, label, GITHUB);
    }

    /**
     * {@link #fetch} for any public HTTPS file whose every hop {@code hosts}
     * allows. Each try starts again from {@code url}, so an expired signed
     * CDN link (Hugging Face's last ~1 h) is simply fetched fresh.
     */
    static void fetch(String url, long size, File dest, Progress p, boolean[] cancel, String label,
                      Hosts hosts) throws IOException {
        IOException last = null;
        int fails = 0;
        byte[] buf = new byte[1 << 16];
        while (true) {
            long have = dest.isFile() ? dest.length() : 0;
            if (have > size) {
                //noinspection ResultOfMethodCallIgnored
                dest.delete();
                have = 0;
            }
            if (have == size) return;
            if (cancel[0]) throw new IOException("paused (" + (have >> 20) + " MB kept for next time)");
            if (fails >= TRIES) throw last;
            HttpURLConnection h = null;
            try {
                h = get(url, have, hosts);
                int code = h.getResponseCode();
                boolean append;
                if (code == 206 && have > 0) {
                    String cr = h.getHeaderField("Content-Range");
                    if (cr == null || !cr.trim().startsWith("bytes " + have + "-")) {
                        throw new IOException("server resumed at the wrong place (" + cr + ")");
                    }
                    append = true;
                } else if (code == 200) {
                    append = false; // no resume support: start this piece over
                    have = 0;
                } else if (code == 416) {
                    //noinspection ResultOfMethodCallIgnored
                    dest.delete();
                    throw new IOException("resume refused (416); starting the piece over");
                } else if (code == 404 || code == 410) {
                    throw new Fatal("the file is missing on the server (" + code + "): " + url);
                } else {
                    throw new IOException("download answered " + code);
                }
                long before = have;
                try (InputStream in = h.getInputStream();
                     OutputStream os = new FileOutputStream(dest, append)) {
                    int n;
                    long done = have;
                    long lastUi = 0;
                    while ((n = in.read(buf)) > 0) {
                        if (done + n > size) throw new IOException("download is bigger than expected");
                        os.write(buf, 0, n);
                        done += n;
                        if (done - lastUi >= (1L << 20)) {
                            lastUi = done;
                            p.onProgress(label, done, size);
                        }
                        if (cancel[0]) break;
                    }
                }
                if (dest.length() > before) fails = 0; // progress made: reset the retry budget
                if (!cancel[0] && dest.length() < size) throw new IOException("connection closed early");
            } catch (Fatal f) {
                throw f;
            } catch (IOException e) {
                last = e;
                fails++;
                Log.w(TAG, "download try " + fails + " failed: " + e.getMessage());
                if (fails >= TRIES || cancel[0]) continue;
                p.onProgress("Connection trouble, retrying (" + fails + "/" + TRIES + ")…",
                        dest.isFile() ? dest.length() : 0, size);
                sleep(fails, cancel);
            } finally {
                if (h != null) h.disconnect();
            }
        }
    }

    /** True for failures retrying won't fix (missing release file, no space, bad host). */
    static boolean isFatal(Throwable e) {
        return e instanceof Fatal;
    }

    /**
     * Unpacks {@code zip} under {@code root} (filesDir/generated), checking
     * every file's SHA-256. Folder entries are only created, never opened as
     * files; parents are made before each file; each file is written to
     * {@code .part} and renamed, so a retry over a half-unpacked folder
     * simply rewrites what it finds.
     */
    static void unpack(File root, File zip, HashMap<String, String> want, Progress p, boolean[] cancel)
            throws IOException {
        HashMap<String, String> left = new HashMap<>(want);
        byte[] buf = new byte[1 << 16];
        int done = 0;
        try (ZipInputStream z = new ZipInputStream(new FileInputStream(zip))) {
            ZipEntry e;
            while ((e = z.getNextEntry()) != null) {
                if (cancel[0]) throw new IOException("cancelled");
                String rel = e.getName();
                if (e.isDirectory() || rel.endsWith("/")) {
                    String d = rel.replaceAll("/+$", "");
                    if (!d.isEmpty()) {
                        File dir = prepareOut(root, d + "/.keep").getParentFile();
                        if (!dir.isDirectory()) throw new IOException("can't create folder " + dir);
                    }
                    continue;
                }
                String sha = left.remove(rel);
                if (sha == null || !safe(rel)) throw new IOException("unexpected file in the clip pack: " + rel);
                File out = prepareOut(root, rel);
                File tmp = new File(out.getPath() + ".part");
                if (tmp.isDirectory()) deleteTree(tmp);
                MessageDigest md = digest();
                try (OutputStream os = new FileOutputStream(tmp)) {
                    int n;
                    while ((n = z.read(buf)) > 0) {
                        os.write(buf, 0, n);
                        md.update(buf, 0, n);
                    }
                }
                if (!sha.equals(hex(md.digest()))) {
                    //noinspection ResultOfMethodCallIgnored
                    tmp.delete();
                    throw new IOException(rel + " in the clip pack is corrupt");
                }
                if (out.exists() && !out.delete()) throw new IOException("can't replace " + out);
                if (!tmp.renameTo(out)) throw new IOException("can't rename " + tmp);
                p.onProgress("Unpacking her clips…", ++done, want.size());
            }
        }
        if (!left.isEmpty()) throw new IOException("the clip pack is missing " + left.size() + " files");
    }

    /** A failure retrying won't fix (missing release file, no space, bad host). */
    static final class Fatal extends IOException {
        Fatal(String m) {
            super(m);
        }
    }

    private static HttpURLConnection open(String url) throws IOException {
        HttpURLConnection h = (HttpURLConnection) new URL(url).openConnection();
        h.setInstanceFollowRedirects(false);
        h.setConnectTimeout(20_000);
        h.setReadTimeout(readTimeoutMs);
        h.setUseCaches(false);
        // anonymous: a generic agent, no token, no cookies (no CookieHandler is ever installed)
        h.setRequestProperty("User-Agent", USER_AGENT);
        // byte offsets must match the file on the release (Range resume), so never gzip
        h.setRequestProperty("Accept-Encoding", "identity");
        return h;
    }

    /** Backoff: 2 s, 4 s, 8 s ... capped at 30 s; wakes early when cancelled. */
    static long backoffMs(int attempt) {
        return Math.min(30_000L, 1000L << Math.min(Math.max(attempt, 1), 5));
    }

    private static void sleep(int attempt, boolean[] cancel) {
        long end = System.currentTimeMillis() + backoffMs(attempt);
        try {
            while (!cancel[0] && System.currentTimeMillis() < end) Thread.sleep(200);
        } catch (InterruptedException ignored) {
            Thread.currentThread().interrupt();
        }
    }

    private static String sha256(File f, boolean[] cancel) throws IOException {
        MessageDigest md = digest();
        byte[] buf = new byte[1 << 16];
        try (InputStream in = new FileInputStream(f)) {
            int n;
            while ((n = in.read(buf)) > 0) {
                md.update(buf, 0, n);
                if (cancel[0]) throw new IOException("cancelled");
            }
        }
        return hex(md.digest());
    }

    private static MessageDigest digest() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    private static String hex(byte[] b) {
        StringBuilder s = new StringBuilder(b.length * 2);
        for (byte x : b) s.append(String.format("%02x", x));
        return s.toString();
    }

    private static String readSmall(File f) {
        try (RandomAccessFile r = new RandomAccessFile(f, "r")) {
            byte[] b = new byte[(int) Math.min(128, r.length())];
            r.readFully(b);
            return new String(b, "UTF-8").trim();
        } catch (IOException e) {
            return "";
        }
    }
}
