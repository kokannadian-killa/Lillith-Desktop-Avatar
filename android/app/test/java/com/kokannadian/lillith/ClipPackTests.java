package com.kokannadian.lillith;

import com.sun.net.httpserver.Headers;
import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Properties;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.HashMap;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/**
 * JVM unit tests for clip-pack piece parsing, the real Range-resuming fetch
 * (loopback server: redirect, dropped connection, corrupt copy, 404, pause),
 * the host allow-list, public URLs, checksum reject, join, and the Info path.
 * No device, no Gradle, no real GitHub.
 *
 *   android/clippack-tests.sh
 */
public final class ClipPackTests {
    private static int fails = 0;

    public static void main(String[] args) throws Exception {
        File tmp = Files.createTempDirectory("clippack-tests").toFile();
        try {
            testParsePiecesList();
            testParsePiecesListRejectsBad();
            testPieceNameOk();
            testJoinFiles();
            testChecksumMismatchRejection(tmp);
            testResumePartialPiece(tmp);
            testHostAllowList();
            testPurgeStale(tmp);
            testUnpackRealLayout(tmp);
            testPublicUrlAndBackoff();
            testSingleFileInfoProperties();
            testMultiPieceInfoProperties();
        } finally {
            deleteTree(tmp);
        }
        if (fails > 0) {
            System.err.println("FAIL: " + fails + " assertion(s)");
            System.exit(1);
        }
        System.out.println("ClipPackTests: all passed");
    }

    private static void testParsePiecesList() throws Exception {
        String body = ""
                + "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  10  pack.zip.part1\n"
                + "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  5  pack.zip.part2\n";
        List<ClipPack.Piece> list = ClipPack.parsePiecesList(
                new ByteArrayInputStream(body.getBytes(StandardCharsets.UTF_8)));
        check("parse count", list.size() == 2);
        check("parse name1", "pack.zip.part1".equals(list.get(0).name));
        check("parse size1", list.get(0).size == 10);
        check("parse sha1", list.get(0).sha256.startsWith("aaaa"));
        check("parse name2", "pack.zip.part2".equals(list.get(1).name));
        check("empty list", ClipPack.parsePiecesList(
                new ByteArrayInputStream(new byte[0])).isEmpty());
        check("comments ignored", ClipPack.parsePiecesList(
                new ByteArrayInputStream("# hi\n\n".getBytes(StandardCharsets.UTF_8))).isEmpty());
    }

    private static void testParsePiecesListRejectsBad() {
        expectFail("bad sha width", () -> ClipPack.parsePiecesList(
                new ByteArrayInputStream("abcd  1  pack.zip.part1\n".getBytes(StandardCharsets.UTF_8))));
        expectFail("bad name", () -> ClipPack.parsePiecesList(
                new ByteArrayInputStream(
                        ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  1  ../x\n")
                                .getBytes(StandardCharsets.UTF_8))));
        expectFail("part0 banned", () -> ClipPack.parsePiecesList(
                new ByteArrayInputStream(
                        ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  1  pack.zip.part0\n")
                                .getBytes(StandardCharsets.UTF_8))));
    }

    private static void testPieceNameOk() {
        check("part1 ok", ClipPack.pieceNameOk("Lillith-abc-android-clips.zip.part1"));
        check("part12 ok", ClipPack.pieceNameOk("pack.zip.part12"));
        check("slash bad", !ClipPack.pieceNameOk("a/b.part1"));
        check("no part bad", !ClipPack.pieceNameOk("pack.zip"));
        check("part0 bad", !ClipPack.pieceNameOk("pack.zip.part0"));
    }

    private static void testJoinFiles() throws Exception {
        File dir = Files.createTempDirectory("join").toFile();
        try {
            File a = new File(dir, "a"); File b = new File(dir, "b"); File out = new File(dir, "out");
            write(a, new byte[] {1, 2, 3, 4});
            write(b, new byte[] {5, 6});
            boolean[] cancel = {false};
            List<File> parts = Arrays.asList(a, b);
            ClipPack.joinFiles(parts, out, 6, cancel);
            check("join bytes", Arrays.equals(Files.readAllBytes(out.toPath()),
                    new byte[] {1, 2, 3, 4, 5, 6}));
            expectFail("join size mismatch", () -> ClipPack.joinFiles(parts, out, 5, cancel));
        } finally {
            deleteTree(dir);
        }
    }

    private static void testChecksumMismatchRejection(File tmp) throws Exception {
        File good = new File(tmp, "good.bin");
        File bad = new File(tmp, "bad.bin");
        byte[] data = "clip-pack-piece-bytes".getBytes(StandardCharsets.UTF_8);
        write(good, data);
        write(bad, "wrong-bytes-here!!!!".getBytes(StandardCharsets.UTF_8));
        boolean[] cancel = {false};
        String sha = ClipPack.fileSha256(good, cancel);
        check("sha len", sha.length() == 64);
        check("good matches", sha.equals(ClipPack.fileSha256(good, cancel)));
        check("bad rejects", !sha.equals(ClipPack.fileSha256(bad, cancel)));
        // pieces.list line for the good file would carry that sha; a corrupt
        // download is deleted when sha mismatches (same check downloadPieces uses).
        String line = String.format(Locale.US, "%s  %d  pack.zip.part1\n", sha, data.length);
        List<ClipPack.Piece> list = ClipPack.parsePiecesList(
                new ByteArrayInputStream(line.getBytes(StandardCharsets.UTF_8)));
        check("piece sha wired", list.get(0).sha256.equals(sha));
        check("mismatch detected", !list.get(0).sha256.equals(ClipPack.fileSha256(bad, cancel)));
    }

    /**
     * Drives the real {@link ClipPack#fetch} / {@link ClipPack#downloadPiece}
     * against a loopback server that redirects like github.com (302 to a
     * "CDN" path), honours Range, drops the first connection half way, and
     * serves one corrupt copy: the piece must resume with Range, retry, reject
     * the bad checksum, refetch and end up byte-identical.
     */
    private static void testResumePartialPiece(File tmp) throws Exception {
        byte[] payload = new byte[300_000];
        for (int i = 0; i < payload.length; i++) payload[i] = (byte) (i * 31);
        AtomicInteger rangeHits = new AtomicInteger();
        AtomicInteger cdnHits = new AtomicInteger();
        AtomicInteger corruptLeft = new AtomicInteger(0);
        HttpServer server = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
        final String base = "http://127.0.0.1:";
        server.createContext("/o/r/releases/download/t/pack.zip.part1", ex -> {
            ex.getResponseHeaders().add("Location", base + server.getAddress().getPort() + "/cdn/pack.zip.part1?sig=x");
            ex.sendResponseHeaders(302, -1);
            ex.close();
        });
        server.createContext("/o/r/releases/download/t/missing.part1", ex -> {
            ex.sendResponseHeaders(404, -1);
            ex.close();
        });
        server.createContext("/cdn/pack.zip.part1", ex -> {
            int hit = cdnHits.incrementAndGet();
            String range = ex.getRequestHeaders().getFirst("Range");
            int start = 0;
            if (range != null && range.startsWith("bytes=")) {
                rangeHits.incrementAndGet();
                start = Integer.parseInt(range.substring(6, range.indexOf('-')));
            }
            byte[] body = payload.clone();
            if (corruptLeft.get() > 0 && start == 0) {
                corruptLeft.decrementAndGet();
                body[body.length - 1] ^= 0x55;
            }
            byte[] slice = Arrays.copyOfRange(body, start, body.length);
            Headers h = ex.getResponseHeaders();
            h.add("Content-Type", "application/octet-stream");
            if (start > 0) {
                h.add("Content-Range", "bytes " + start + "-" + (body.length - 1) + "/" + body.length);
                ex.sendResponseHeaders(206, slice.length);
            } else {
                ex.sendResponseHeaders(200, slice.length);
            }
            try (OutputStream os = ex.getResponseBody()) {
                if (hit == 1) {
                    // first ever request: send a third, then drop the connection
                    os.write(slice, 0, slice.length / 3);
                    os.flush();
                } else {
                    os.write(slice);
                }
            } catch (IOException drop) {
                // closing without the rest = truncated body for the client
            }
            ex.close();
        });
        java.util.concurrent.ExecutorService pool = Executors.newCachedThreadPool(r -> {
            Thread th = new Thread(r, "clippack-test-http");
            th.setDaemon(true);
            return th;
        });
        server.setExecutor(pool);
        server.start();
        ClipPack.testAllowLoopback = true;
        ClipPack.readTimeoutMs = 2000;
        try {
            String url = base + server.getAddress().getPort() + "/o/r/releases/download/t/pack.zip.part1";
            boolean[] cancel = {false};
            ClipPack.Progress quiet = (w, d, t) -> { };

            // 1) fetch(): dropped connection -> retry resumes with Range -> complete
            File part = new File(tmp, "fetch.partial");
            ClipPack.fetch(url, payload.length, part, quiet, cancel, "t");
            check("fetch completed", part.length() == payload.length);
            check("fetch resumed with Range", rangeHits.get() >= 1);
            check("fetch bytes match", MessageDigest.isEqual(payload, Files.readAllBytes(part.toPath())));

            // 2) pre-seeded partial resumes from where it stopped
            File dir = new File(tmp, "pieces");
            check("mkdir", dir.mkdirs());
            File seeded = new File(dir, "pack.zip.part1.partial");
            try (FileOutputStream os = new FileOutputStream(seeded)) {
                os.write(payload, 0, payload.length / 2);
            }
            int before = rangeHits.get();
            ClipPack.Piece piece = new ClipPack.Piece("pack.zip.part1", payload.length, shaHex(payload));
            File got = ClipPack.downloadPiece(piece, url, dir, quiet, cancel, "t");
            check("piece resumed via Range", rangeHits.get() == before + 1);
            check("piece verified + renamed", got.getName().equals("pack.zip.part1") && !seeded.exists());
            check("piece sha", ClipPack.fileSha256(got, cancel).equals(shaHex(payload)));

            // 3) already-verified piece: no network at all
            int hits = cdnHits.get();
            ClipPack.downloadPiece(piece, url, dir, quiet, cancel, "t");
            check("verified piece skipped", cdnHits.get() == hits);

            // 4) one corrupt copy: rejected by SHA-256, refetched, then good
            check("delete piece", got.delete());
            corruptLeft.set(1);
            File again = ClipPack.downloadPiece(piece, url, dir, quiet, cancel, "t");
            check("corrupt copy refetched", corruptLeft.get() == 0
                    && ClipPack.fileSha256(again, cancel).equals(shaHex(payload)));

            // 5) always corrupt: fails after the one refetch, nothing left behind
            check("delete piece 2", again.delete());
            corruptLeft.set(5);
            try {
                ClipPack.downloadPiece(piece, url, dir, quiet, cancel, "t");
                check("persistent corruption rejected", false);
            } catch (IOException e) {
                check("persistent corruption is fatal (release changed)", ClipPack.isFatal(e)
                        && e.getMessage().startsWith("release asset changed, update the app"));
            }
            check("no bad piece kept", !new File(dir, "pack.zip.part1").exists());

            // 6) 404 is fatal (no endless retries)
            File miss = new File(tmp, "miss.partial");
            try {
                ClipPack.fetch(base + server.getAddress().getPort() + "/o/r/releases/download/t/missing.part1",
                        10, miss, quiet, cancel, "t");
                check("404 fails", false);
            } catch (IOException e) {
                check("404 is fatal", ClipPack.isFatal(e));
            }

            // 7) pause: cancel flag stops before any request
            boolean[] stop = {true};
            expectFail("paused fetch stops", () ->
                    ClipPack.fetch(url, payload.length, new File(tmp, "never"), quiet, stop, "t"));
        } finally {
            ClipPack.testAllowLoopback = false;
            ClipPack.readTimeoutMs = 60_000;
            server.stop(0);
            pool.shutdownNow();
        }
    }

    private static void testPurgeStale(File tmp) throws Exception {
        File dir = new File(tmp, "stale");
        check("stale mkdir", dir.mkdirs());
        String[] names = {"new.zip.part1", "new.zip.part2.partial", "old.zip.part1", "old.zip.part3.partial",
                "clippack.junk"};
        for (String n : names) write(new File(dir, n), new byte[] {1});
        String sha = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        List<ClipPack.Piece> keep = Arrays.asList(new ClipPack.Piece("new.zip.part1", 1, sha),
                new ClipPack.Piece("new.zip.part2", 1, sha));
        check("purge count", ClipPack.purgeStale(dir, keep) == 3);
        check("current piece kept", new File(dir, "new.zip.part1").isFile());
        check("current partial kept", new File(dir, "new.zip.part2.partial").isFile());
        check("old piece gone", !new File(dir, "old.zip.part1").exists());
        check("old partial gone", !new File(dir, "old.zip.part3.partial").exists());
        check("missing dir ok", ClipPack.purgeStale(new File(tmp, "nope"), keep) == 0);
    }

    private static void testHostAllowList() throws Exception {
        check("github ok", ClipPack.hostOk(new java.net.URL("https://github.com/o/r/releases/download/t/a.part1")));
        check("cdn ok", ClipPack.hostOk(new java.net.URL(
                "https://release-assets.githubusercontent.com/github-production-release-asset/1/x")));
        check("objects cdn ok", ClipPack.hostOk(new java.net.URL("https://objects.githubusercontent.com/x")));
        check("http github refused", !ClipPack.hostOk(new java.net.URL("http://github.com/x")));
        check("other host refused", !ClipPack.hostOk(new java.net.URL("https://example.com/x")));
        check("lookalike refused", !ClipPack.hostOk(new java.net.URL("https://github.com.evil.io/x")));
        check("suffix trick refused", !ClipPack.hostOk(new java.net.URL("https://evilgithubusercontent.com/x")));
        check("loopback refused in app", !ClipPack.hostOk(new java.net.URL("http://127.0.0.1:1/x")));
    }

    private static void testPublicUrlAndBackoff() throws Exception {
        Properties p = new Properties();
        p.setProperty("repo", "kokannadian-killa/Lillith-Desktop-Avatar");
        p.setProperty("tag", "test-build-deadbeef-android");
        p.setProperty("asset", "Lillith-deadbeef-android-clips.zip");
        p.setProperty("size", "100");
        p.setProperty("sha256", "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        p.setProperty("clips", "3");
        p.setProperty("total_clips", "200");
        ClipPack.Info i = new ClipPack.Info(p);
        check("public release url", ClipPack.assetUrl(i, "Lillith-deadbeef-android-clips.zip.part1").equals(
                "https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/releases/download/"
                        + "test-build-deadbeef-android/Lillith-deadbeef-android-clips.zip.part1"));
        check("backoff grows", ClipPack.backoffMs(1) == 2000 && ClipPack.backoffMs(2) == 4000);
        check("backoff capped", ClipPack.backoffMs(50) == 30_000);
    }

    private static void testSingleFileInfoProperties() throws Exception {
        Properties p = new Properties();
        p.setProperty("repo", "kokannadian-killa/Lillith-Desktop-Avatar");
        p.setProperty("tag", "test-build-deadbeef-android");
        p.setProperty("asset", "Lillith-deadbeef-android-clips.zip");
        p.setProperty("size", "100");
        p.setProperty("sha256", "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        p.setProperty("clips", "3");
        p.setProperty("total_clips", "200");
        // no pieces= key: legacy single-file
        ClipPack.Info i = new ClipPack.Info(p);
        check("legacy pieces 0", i.pieces == 0);
        check("legacy asset", i.asset.endsWith(".zip"));
    }

    private static void testMultiPieceInfoProperties() throws Exception {
        Properties p = new Properties();
        p.setProperty("repo", "kokannadian-killa/Lillith-Desktop-Avatar");
        p.setProperty("tag", "test-build-deadbeef-android");
        p.setProperty("asset", "Lillith-deadbeef-android-clips.zip");
        p.setProperty("size", "100");
        p.setProperty("sha256", "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        p.setProperty("clips", "3");
        p.setProperty("total_clips", "200");
        p.setProperty("pieces", "2");
        ClipPack.Info i = new ClipPack.Info(p);
        check("pieces 2", i.pieces == 2);
    }

    private static void check(String name, boolean ok) {
        if (!ok) {
            System.err.println("  FAIL " + name);
            fails++;
        } else {
            System.out.println("  ok   " + name);
        }
    }

    private interface Throwing {
        void run() throws Exception;
    }

    private static void expectFail(String name, Throwing t) {
        try {
            t.run();
            System.err.println("  FAIL " + name + " (expected error)");
            fails++;
        } catch (Exception e) {
            System.out.println("  ok   " + name + " (" + e.getMessage() + ")");
        }
    }

    private static void write(File f, byte[] b) throws IOException {
        try (FileOutputStream os = new FileOutputStream(f)) {
            os.write(b);
        }
    }

    private static String shaHex(byte[] b) throws Exception {
        byte[] d = MessageDigest.getInstance("SHA-256").digest(b);
        StringBuilder s = new StringBuilder();
        for (byte x : d) s.append(String.format("%02x", x));
        return s.toString();
    }

    private static void deleteTree(File f) {
        File[] kids = f.listFiles();
        if (kids != null) for (File k : kids) deleteTree(k);
        //noinspection ResultOfMethodCallIgnored
        f.delete();
    }

    /**
     * Ko's S23 crash ("Couldn't unpack clips: FileNotFoundException:
     * generated/idle_a/layers"): the real clip layout has a sub-folder
     * (idle_a/layers/*.png). Copies a staged copy of the repo's real
     * idle_a + manifest.toml to disk with AssetInstaller's own code
     * (listTree + copyTree, as from the APK's assets), and unpacks a zip of
     * the same layout (with folder entries) with ClipPack.unpack; both again
     * over a half-unpacked, conflicting tree; and checks the zip-slip guard.
     */
    private static void testUnpackRealLayout(File tmp) throws Exception {
        File repoGen = new File("../assets/generated");
        File src = new File(tmp, "apk-assets/generated");
        // what build-apk.sh stages: manifest.toml + the PNGs (frames/ pruned)
        copyFile(new File(repoGen, "manifest.toml"), new File(src, "manifest.toml"));
        ArrayList<String> want = new ArrayList<>();
        want.add("manifest.toml");
        for (String d : new String[] {"idle_a", "idle_a/layers"}) {
            File[] fs = new File(repoGen, d).listFiles();
            check("repo has " + d, fs != null && fs.length > 0);
            for (File f : fs) {
                if (f.isFile() && (f.getName().endsWith(".png") || f.getName().endsWith(".layers.json"))) {
                    copyFile(f, new File(src, d + "/" + f.getName()));
                    want.add(d + "/" + f.getName());
                }
            }
        }
        check("layout has a sub-folder file", want.contains("idle_a/layers/base_sheet.png"));
        check("layout has the layered-art sidecar", want.contains("idle_a/idle_a.layers.json"));
        AssetInstaller.Source dirSource = new AssetInstaller.Source() {
            @Override
            public String[] list(String path) {
                String[] l = new File(src.getParentFile(), path).list();
                return l == null ? new String[0] : l;
            }

            @Override
            public InputStream open(String path) throws IOException {
                return new java.io.FileInputStream(new File(src.getParentFile(), path));
            }
        };
        ArrayList<String> listed = AssetInstaller.listTree(dirSource, "generated");
        check("listTree finds every file at any depth (" + listed.size() + ")",
                new java.util.HashSet<>(listed).equals(new java.util.HashSet<>(want)));
        check("listTree never lists a folder", !listed.contains("idle_a/layers") && !listed.contains("idle_a"));

        File dst = new File(tmp, "files/generated");
        byte[] buf = new byte[1 << 16];
        AssetInstaller.copyTree(dirSource, "generated", listed, dst, null, 0, listed.size(), buf);
        checkSame("asset copy", src, dst, want);

        // retry over a half-unpacked, conflicting tree
        ClipPack.deleteTree(new File(dst, "idle_a/layers"));
        writeFile(new File(dst, "idle_a/layers"), "a FILE where the folder goes".getBytes(StandardCharsets.UTF_8));
        new File(dst, "idle_a/idle_a_sheet.png").delete();
        check("folder squatting on a file name", new File(dst, "idle_a/idle_a_sheet.png/x").mkdirs());
        writeFile(new File(dst, "idle_a/base.png.part"), new byte[] {1});
        new File(dst, "idle_a/base.png.part").delete();
        writeFile(new File(dst, "idle_a/idle_a_sheet.png.part"), new byte[] {1}); // stale partial copy
        AssetInstaller.copyTree(dirSource, "generated", listed, dst, null, 0, listed.size(), buf);
        checkSame("asset copy retry over broken tree", src, dst, want);

        // the clip pack zip, same layout, with folder entries like `zip -r` makes
        File zip = new File(tmp, "layout.zip");
        HashMap<String, String> sums = new HashMap<>();
        try (ZipOutputStream z = new ZipOutputStream(new FileOutputStream(zip))) {
            z.putNextEntry(new ZipEntry("idle_a/"));
            z.closeEntry();
            z.putNextEntry(new ZipEntry("idle_a/layers/"));
            z.closeEntry();
            for (String rel : want) {
                z.putNextEntry(new ZipEntry(rel));
                byte[] b = Files.readAllBytes(new File(src, rel).toPath());
                z.write(b);
                z.closeEntry();
                sums.put(rel, sha(b));
            }
        }
        File dst2 = new File(tmp, "files2/generated");
        ClipPack.unpack(dst2, zip, sums, (w, d, t) -> { }, new boolean[1]);
        checkSame("pack unpack", src, dst2, want);
        ClipPack.deleteTree(new File(dst2, "idle_a/layers"));
        writeFile(new File(dst2, "idle_a/layers"), new byte[] {7});
        new File(dst2, "idle_a/idle_a_sheet.png").delete();
        new File(dst2, "idle_a/idle_a_sheet.png").mkdirs();
        ClipPack.unpack(dst2, zip, sums, (w, d, t) -> { }, new boolean[1]);
        checkSame("pack unpack retry over broken tree", src, dst2, want);

        // zip-slip: still refused
        File evil = new File(tmp, "evil.zip");
        try (ZipOutputStream z = new ZipOutputStream(new FileOutputStream(evil))) {
            z.putNextEntry(new ZipEntry("../escaped.png"));
            z.write(1);
            z.closeEntry();
        }
        HashMap<String, String> evilSums = new HashMap<>();
        evilSums.put("../escaped.png", sha(new byte[] {1}));
        expectFail("zip-slip entry refused", () -> ClipPack.unpack(dst2, evil, evilSums, (w, d, t) -> { }, new boolean[1]));
        check("nothing escaped", !new File(dst2.getParentFile(), "escaped.png").exists());
        File outside = new File(tmp, "outside");
        outside.mkdirs();
        Files.createSymbolicLink(new File(dst2, "linked").toPath(), outside.toPath());
        expectFail("symlinked folder escape refused", () -> ClipPack.prepareOut(dst2, "linked/x.png"));
        expectFail("absolute path refused", () -> ClipPack.prepareOut(dst2, "/etc/x.png"));
        expectFail("dot segment refused", () -> ClipPack.prepareOut(dst2, "idle_a/./x.png"));
    }

    private static void checkSame(String what, File src, File dst, List<String> rels) throws Exception {
        int bad = 0;
        for (String rel : rels) {
            File d = new File(dst, rel);
            if (!d.isFile() || !Arrays.equals(Files.readAllBytes(new File(src, rel).toPath()),
                    Files.readAllBytes(d.toPath()))) {
                bad++;
                System.out.println("    differs: " + rel);
            }
        }
        check(what + ": all " + rels.size() + " files on disk and identical", bad == 0);
        String[] left = new File(dst, "idle_a").list((dir, n) -> n.endsWith(".part"));
        check(what + ": no .part left", left == null || left.length == 0);
    }

    private static void copyFile(File a, File b) throws IOException {
        b.getParentFile().mkdirs();
        Files.copy(a.toPath(), b.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
    }

    private static void writeFile(File f, byte[] b) throws IOException {
        f.getParentFile().mkdirs();
        try (FileOutputStream o = new FileOutputStream(f)) {
            o.write(b);
        }
    }

    private static String sha(byte[] b) throws Exception {
        StringBuilder s = new StringBuilder();
        for (byte x : MessageDigest.getInstance("SHA-256").digest(b)) s.append(String.format("%02x", x));
        return s.toString();
    }
}
