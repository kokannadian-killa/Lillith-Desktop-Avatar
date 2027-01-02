package com.kokannadian.lillith;

import android.content.Context;
import android.util.Log;

import java.io.File;
import java.io.IOException;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Locale;
import java.util.Set;

/**
 * The optional chat-model download (a GGUF from Hugging Face), started only
 * when the user taps Download in setup or chat settings ({@link ModelActivity}
 * -> {@link ModelService}).
 *
 * Anonymous: plain HTTPS GETs through {@link ClipPack#fetch} (no token, no
 * cookies, no account, a generic User-Agent, no telemetry), and only to
 * huggingface.co and the HF CDN hosts in {@link #HOSTS} (every redirect hop is
 * checked). Each file is pinned to a commit revision, and its size and SHA-256
 * are Hugging Face's LFS oid for that revision. The download resumes with
 * HTTP Range into {@code <name>.part}, is checked in full against the SHA-256,
 * then renamed. Models live in the app's external files dir (models/), so the
 * user can see them in a file manager.
 *
 * The chat itself never touches this class or the network: {@link LocalLlm}
 * only opens the finished file.
 */
final class ModelDownload {
    private static final String TAG = "lillith_model";

    /** One downloadable GGUF, pinned. */
    static final class Model {
        final String id, name, repo, revision, file, sha256, note;
        final long size;
        /** Total RAM (GB) it wants; below this setup suggests the smaller one. */
        final int minRamGb;
        /** Full URL instead of the Hugging Face one (tests only). */
        String fixedUrl;

        Model(String id, String name, String repo, String revision, String file, long size, String sha256,
              int minRamGb, String note) {
            this.id = id;
            this.name = name;
            this.repo = repo;
            this.revision = revision;
            this.file = file;
            this.size = size;
            this.sha256 = sha256;
            this.minRamGb = minRamGb;
            this.note = note;
        }

        String url() {
            if (fixedUrl != null) return fixedUrl;
            return origin + repo + "/resolve/" + revision + "/" + file;
        }
    }

    /**
     * Verified with the Hugging Face API (models/<repo> + paths-info at the
     * pinned revision) on 2026-12-04: public, not gated; size and sha256 are
     * the LFS oid. Both GGUFs embed Dolphin's ChatML chat template.
     */
    static final Model SMALL = new Model("dolphin3-3b-q4km", "Dolphin 3.0 Llama 3.2 3B (Q4_K_M)",
            "bartowski/Dolphin3.0-Llama3.2-3B-GGUF", "ac6b1ee98e3864ebd5998216f800a07d74b166b5",
            "Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf", 2_019_382_400L,
            "5d6d02eeefa1ab5dbf23f97afdf5c2c95ad3d946dc3b6e9ab72e6c1637d54177", 4,
            "fast uncensored 3B; recommended default for snappy replies on any phone");
    static final Model LARGE = new Model("dolphin3-8b-q4_0", "Dolphin 3.0 Llama 3.1 8B (Q4_0)",
            "dphn/Dolphin3.0-Llama3.1-8B-GGUF", "c1300a3fc6a553826e193d3046099668ab4cbac9",
            "Dolphin3.0-Llama3.1-8B-Q4_0.gguf", 4_661_223_296L,
            "56d0c669d970ae38ef2ff7b9d7588ef32783b9bd0484b413dc5dd866b739b058", 8,
            "standard Dolphin; for phones with 8 GB of RAM or more");
    /**
     * The recommended default: huihui-ai's abliterated Dolphin 3.0 Llama 3.1
     * 8B (refusal direction removed), quantized by mradermacher (Q4_K_M; the
     * repo has no Q4_0). No abliterated Dolphin 3.0 3B exists on the Hub
     * (searched 2026-12-04), so small phones get the standard 3B.
     */
    static final Model ABLITERATED = new Model("dolphin3-8b-abliterated-q4km",
            "Dolphin 3.0 Llama 3.1 8B abliterated (Q4_K_M)",
            "mradermacher/Dolphin3.0-Llama3.1-8B-abliterated-GGUF", "a58298bb7ca5393024d1844e97cc5e078bb002c1",
            "Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf", 4_920_746_784L,
            "66068764f4a5dcd25619357bd24f656509edb6371f5735c1b0df406280119c6a", 8,
            "abliterated (no refusals); recommended for phones with 8 GB of RAM or more (S23 Ultra)");
    static final Model[] ALL = {SMALL, ABLITERATED, LARGE};

    /**
     * Exact hosts a model download may touch, HTTPS only: huggingface.co, and
     * the CDN it redirects to. us.aws.cdn.hf.co is the one observed from this
     * box (2026-12-04: one 302 from huggingface.co); the others are the HF
     * CDN hosts other regions / older LFS files are served from.
     */
    static final Set<String> HOSTS = new HashSet<>(Arrays.asList(
            "huggingface.co",
            "us.aws.cdn.hf.co", "eu.aws.cdn.hf.co",
            "cas-bridge.xethub.hf.co",
            "cdn-lfs.hf.co", "cdn-lfs-us-1.hf.co", "cdn-lfs-eu-1.hf.co"));
    static final ClipPack.Hosts HF = h -> HOSTS.contains(h.toLowerCase(Locale.US));

    /** Where the files come from (tests point it at a loopback server). */
    static volatile String origin = "https://huggingface.co/";

    /** Free space kept on top of what the download still needs. */
    static final long MARGIN = 300L << 20;

    private ModelDownload() {}

    /** "GGUF" magic + version 2 or 3. */
    static boolean isGguf(File f) {
        byte[] h = new byte[8];
        try (java.io.FileInputStream in = new java.io.FileInputStream(f)) {
            int n = 0;
            while (n < 8) {
                int r = in.read(h, n, 8 - n);
                if (r < 0) return false;
                n += r;
            }
        } catch (IOException e) {
            return false;
        }
        int ver = (h[4] & 0xff) | (h[5] & 0xff) << 8 | (h[6] & 0xff) << 16 | (h[7] & 0xff) << 24;
        return h[0] == 'G' && h[1] == 'G' && h[2] == 'U' && h[3] == 'F' && (ver == 2 || ver == 3);
    }

    static Model byId(String id) {
        for (Model m : ALL) if (m.id.equals(id)) return m;
        return null;
    }

    /** filesDir-external models/ (visible in a file manager); internal files dir if no external storage. */
    static File dir(Context c) {
        return ModelConfig.modelsDir(c);
    }

    static File file(File dir, Model m) {
        return new File(dir, m.file);
    }

    static File part(File dir, Model m) {
        return new File(dir, m.file + ".part");
    }

    /** True when the finished, checked file is there (size check; the sha was checked before the rename). */
    static boolean installed(File dir, Model m) {
        File f = file(dir, m);
        return f.isFile() && f.length() == m.size;
    }

    /** Bytes already downloaded (resumable). */
    static long have(File dir, Model m) {
        if (installed(dir, m)) return m.size;
        File p = part(dir, m);
        return p.isFile() ? Math.min(p.length(), m.size) : 0;
    }

    /**
     * Blocking; call off the UI thread ({@link ModelService} does). Downloads
     * {@code m} into {@code dir}, resuming a .part, checks the whole file's
     * SHA-256 and renames it. Returns the finished file. A bad hash deletes the
     * .part and fails ({@link ClipPack.Fatal}: retrying the same bytes won't help).
     */
    static File download(File dir, Model m, long usableSpace, ClipPack.Progress p, boolean[] cancel)
            throws IOException {
        if (!dir.isDirectory() && !dir.mkdirs() && !dir.isDirectory()) throw new IOException("can't create " + dir);
        File done = file(dir, m);
        if (installed(dir, m)) return done;
        File part = part(dir, m);
        if (part.isDirectory()) ClipPack.deleteTree(part);
        long have = part.isFile() ? part.length() : 0;
        if (have > m.size) {
            //noinspection ResultOfMethodCallIgnored
            part.delete();
            have = 0;
        }
        long need = m.size - have + MARGIN;
        if (usableSpace < need) {
            throw new ClipPack.Fatal("not enough free storage for " + m.name + ": need "
                    + (need >> 20) + " MB, have " + (usableSpace >> 20) + " MB");
        }
        ClipPack.fetch(m.url(), m.size, part, p, cancel, "Downloading " + m.name + "…", HF);
        if (cancel[0]) throw new IOException("paused (" + (part.length() >> 20) + " MB kept for next time)");
        p.onProgress("Checking the download (SHA-256)…", 0, 1);
        String got = ClipPack.fileSha256(part, cancel);
        if (cancel[0]) throw new IOException("paused while checking (the download is kept)");
        if (!m.sha256.equals(got)) {
            //noinspection ResultOfMethodCallIgnored
            part.delete();
            Log.e(TAG, m.file + " sha256 " + got + " != " + m.sha256);
            throw new ClipPack.Fatal("the downloaded file is corrupt (SHA-256 mismatch), so it was deleted. "
                    + "Tap Download to fetch it again.");
        }
        if (!isGguf(part)) {
            //noinspection ResultOfMethodCallIgnored
            part.delete();
            throw new ClipPack.Fatal("the download isn't a GGUF model file, so it was deleted.");
        }
        if (done.exists() && !done.delete()) throw new IOException("can't replace " + done);
        if (!part.renameTo(done)) throw new IOException("can't rename " + part + " to " + done);
        Log.i(TAG, m.file + " downloaded and verified");
        return done;
    }
}
