package com.kokannadian.lillith;

import com.sun.net.httpserver.Headers;
import com.sun.net.httpserver.HttpServer;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Host JVM tests for the GGUF download (host allow-list, resume, bad hash,
 * free space, catalog pins) and the chat prompt formatting (ChatML, Llama 3,
 * streamed UTF-8), plus model sizing. No device, no network beyond loopback.
 */
public final class ModelChatTests {
    private static int fails = 0;

    public static void main(String[] args) throws Exception {
        File tmp = Files.createTempDirectory("lillith-model-test").toFile();
        try {
            testCatalogPinned();
            testHostAllowList();
            testDownloadResumeBadHashAndRedirects(tmp);
            testTemplates();
            testUtf8Stream();
            testSizing();
        } finally {
            ClipPack.deleteTree(tmp);
        }
        if (fails > 0) {
            System.out.println("FAILED: " + fails);
            System.exit(1);
        }
        System.out.println("ALL MODEL/CHAT TESTS PASSED");
    }

    private static void check(String what, boolean ok) {
        System.out.println((ok ? "  ok   " : "  FAIL ") + what);
        if (!ok) fails++;
    }

    private static void testCatalogPinned() throws Exception {
        for (ModelDownload.Model m : ModelDownload.ALL) {
            URL u = new URL(m.url());
            check(m.id + " https huggingface.co", "https".equals(u.getProtocol()) && "huggingface.co".equals(u.getHost()));
            check(m.id + " pinned to a commit", m.revision.matches("[0-9a-f]{40}")
                    && m.url().contains("/resolve/" + m.revision + "/"));
            check(m.id + " sha256 hex", m.sha256.matches("[0-9a-f]{64}"));
            check(m.id + " gguf file", m.file.endsWith(".gguf") && m.size > 1_000_000_000L);
            check(m.id + " own host allowed", ClipPack.hostOk(u, ModelDownload.HF));
        }
        check("small is the 3B Q4_K_M", ModelDownload.SMALL.file.equals("Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf")
                && ModelDownload.SMALL.size == 2_019_382_400L);
        check("large is the 8B Q4_0", ModelDownload.LARGE.file.equals("Dolphin3.0-Llama3.1-8B-Q4_0.gguf")
                && ModelDownload.LARGE.size == 4_661_223_296L);
        check("byId", ModelDownload.byId("dolphin3-8b-q4_0") == ModelDownload.LARGE && ModelDownload.byId("x") == null);
    }

    private static void testHostAllowList() throws Exception {
        ClipPack.Hosts hf = ModelDownload.HF;
        check("huggingface.co ok", ClipPack.hostOk(new URL("https://huggingface.co/a/b"), hf));
        check("observed CDN ok", ClipPack.hostOk(new URL("https://us.aws.cdn.hf.co/xet-bridge-us/x?X-Amz=1"), hf));
        check("case-insensitive", ClipPack.hostOk(new URL("https://HuggingFace.co/a"), hf));
        check("plain http refused", !ClipPack.hostOk(new URL("http://huggingface.co/a"), hf));
        check("lookalike suffix refused", !ClipPack.hostOk(new URL("https://huggingface.co.evil.com/a"), hf));
        check("lookalike prefix refused", !ClipPack.hostOk(new URL("https://xhuggingface.co/a"), hf));
        check("subdomain of CDN refused (exact match)", !ClipPack.hostOk(new URL("https://evil.us.aws.cdn.hf.co/a"), hf));
        check("hf.co itself refused", !ClipPack.hostOk(new URL("https://hf.co/a"), hf));
        check("github refused for models", !ClipPack.hostOk(new URL("https://github.com/a"), hf));
        check("userinfo refused", !ClipPack.hostOk(new URL("https://user:pw@huggingface.co/a"), hf));
        check("loopback refused outside tests", !ClipPack.hostOk(new URL("http://127.0.0.1:1/a"), hf));
        check("clip pack still github only", ClipPack.hostOk(new URL("https://objects.githubusercontent.com/x"))
                && !ClipPack.hostOk(new URL("https://huggingface.co/x")));
        check("generic user agent", "Mozilla/5.0".equals(ClipPack.USER_AGENT));
    }

    private static String shaHex(byte[] b) throws Exception {
        StringBuilder s = new StringBuilder();
        for (byte x : MessageDigest.getInstance("SHA-256").digest(b)) s.append(String.format("%02x", x));
        return s.toString();
    }

    private static void testDownloadResumeBadHashAndRedirects(File tmp) throws Exception {
        byte[] payload = new byte[400_000];
        for (int i = 0; i < payload.length; i++) payload[i] = (byte) (i * 7 + 3);
        String sha = shaHex(payload);
        AtomicInteger rangeHits = new AtomicInteger();
        AtomicInteger hits = new AtomicInteger();
        AtomicInteger corrupt = new AtomicInteger();
        AtomicReference<String> ua = new AtomicReference<>();
        AtomicReference<String> cookie = new AtomicReference<>("unset");
        AtomicReference<String> auth = new AtomicReference<>("unset");
        HttpServer server = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
        final String base = "http://127.0.0.1:";
        server.createContext("/o/m/resolve/", ex -> {
            String path = ex.getRequestURI().getPath();
            String loc;
            if (path.endsWith("/evil.gguf")) loc = "https://evil.example.com/m.gguf";
            else if (path.endsWith("/plain.gguf")) loc = "http://us.aws.cdn.hf.co/m.gguf";
            else loc = base + server.getAddress().getPort() + "/cdn/m.gguf?X-Amz-Signature=abc";
            ex.getResponseHeaders().add("Location", loc);
            ex.sendResponseHeaders(302, -1);
            ex.close();
        });
        server.createContext("/cdn/m.gguf", ex -> {
            int hit = hits.incrementAndGet();
            ua.set(ex.getRequestHeaders().getFirst("User-Agent"));
            cookie.set(ex.getRequestHeaders().getFirst("Cookie"));
            auth.set(ex.getRequestHeaders().getFirst("Authorization"));
            String range = ex.getRequestHeaders().getFirst("Range");
            int start = 0;
            if (range != null && range.startsWith("bytes=")) {
                rangeHits.incrementAndGet();
                start = Integer.parseInt(range.substring(6, range.indexOf('-')));
            }
            byte[] body = payload.clone();
            if (corrupt.get() > 0) body[body.length / 2] ^= 0x5a;
            byte[] slice = Arrays.copyOfRange(body, start, body.length);
            Headers h = ex.getResponseHeaders();
            if (start > 0) {
                h.add("Content-Range", "bytes " + start + "-" + (body.length - 1) + "/" + body.length);
                ex.sendResponseHeaders(206, slice.length);
            } else {
                ex.sendResponseHeaders(200, slice.length);
            }
            try (OutputStream os = ex.getResponseBody()) {
                if (hit == 1) { // first request: a quarter, then the connection drops
                    os.write(slice, 0, slice.length / 4);
                    os.flush();
                } else {
                    os.write(slice);
                }
            } catch (IOException drop) {
                // truncated body
            }
            ex.close();
        });
        server.setExecutor(Executors.newCachedThreadPool(r -> {
            Thread th = new Thread(r, "model-test-http");
            th.setDaemon(true);
            return th;
        }));
        server.start();
        String oldOrigin = ModelDownload.origin;
        ClipPack.testAllowLoopback = true;
        ClipPack.readTimeoutMs = 2000;
        try {
            ModelDownload.origin = base + server.getAddress().getPort() + "/";
            boolean[] cancel = {false};
            ClipPack.Progress quiet = (w, d, t) -> { };
            File dir = new File(tmp, "models");
            ModelDownload.Model m = new ModelDownload.Model("t", "Test", "o/m",
                    "0123456789abcdef0123456789abcdef01234567", "m.gguf", payload.length, sha, 4, "test");

            // 1) not enough space: refused before any request
            try {
                ModelDownload.download(dir, m, 1000, quiet, cancel);
                check("no-space refused", false);
            } catch (IOException e) {
                check("no-space is fatal", ClipPack.isFatal(e) && e.getMessage().contains("free storage"));
            }
            check("no request made without space", hits.get() == 0);

            // 2) dropped connection -> Range resume -> sha checked -> renamed
            File got = ModelDownload.download(dir, m, Long.MAX_VALUE, quiet, cancel);
            check("download completes", got.isFile() && got.length() == payload.length);
            check("resumed with Range", rangeHits.get() >= 1);
            check("verified bytes", shaHex(Files.readAllBytes(got.toPath())).equals(sha));
            check("no .part left", !ModelDownload.part(dir, m).exists());
            check("installed", ModelDownload.installed(dir, m) && ModelDownload.have(dir, m) == payload.length);
            check("anonymous: generic UA", "Mozilla/5.0".equals(ua.get()));
            check("anonymous: no cookie", cookie.get() == null);
            check("anonymous: no auth header", auth.get() == null);

            // 3) installed file is not fetched again
            int before = hits.get();
            ModelDownload.download(dir, m, Long.MAX_VALUE, quiet, cancel);
            check("installed file skipped", hits.get() == before);
            check("delete", got.delete());

            // 4) a seeded .part resumes from its length
            File part = ModelDownload.part(dir, m);
            Files.write(part.toPath(), Arrays.copyOf(payload, 150_000));
            int r0 = rangeHits.get();
            ModelDownload.download(dir, m, Long.MAX_VALUE, quiet, cancel);
            check("seeded .part resumed via Range", rangeHits.get() == r0 + 1);
            check("delete 2", ModelDownload.file(dir, m).delete());

            // 5) bad hash: .part deleted, nothing installed, fatal
            corrupt.set(1);
            try {
                ModelDownload.download(dir, m, Long.MAX_VALUE, quiet, cancel);
                check("bad hash rejected", false);
            } catch (IOException e) {
                check("bad hash is fatal", ClipPack.isFatal(e) && e.getMessage().contains("SHA-256"));
            }
            check("bad .part deleted", !ModelDownload.part(dir, m).exists());
            check("bad file not installed", !ModelDownload.file(dir, m).exists());
            corrupt.set(0);

            // 6) redirect to a host off the allow-list / to plain http: fatal, nothing written
            for (String f : new String[]{"evil.gguf", "plain.gguf"}) {
                ModelDownload.Model bad = new ModelDownload.Model("b", "Bad", "o/m",
                        "0123456789abcdef0123456789abcdef01234567", f, payload.length, sha, 4, "test");
                try {
                    ModelDownload.download(dir, bad, Long.MAX_VALUE, quiet, cancel);
                    check(f + " redirect refused", false);
                } catch (IOException e) {
                    check(f + " redirect refused (fatal)", ClipPack.isFatal(e)
                            && e.getMessage().contains("unexpected download host"));
                }
                check(f + " nothing installed", !ModelDownload.file(dir, bad).exists());
            }
        } finally {
            ModelDownload.origin = oldOrigin;
            ClipPack.testAllowLoopback = false;
            ClipPack.readTimeoutMs = 60_000;
            server.stop(0);
        }
    }

    private static List<String[]> chat() {
        List<String[]> t = new ArrayList<>();
        t.add(new String[]{"system", "You are Lily."});
        t.add(new String[]{"user", "hi"});
        t.add(new String[]{"assistant", "Hello, mortal."});
        t.add(new String[]{"user", "again"});
        return t;
    }

    private static void testTemplates() {
        check("detect chatml (Dolphin 3.0 GGUF)", ChatTemplate.detect(
                "{% for message in messages %}{{'<|im_start|>' + message['role'] + '\\n'") == ChatTemplate.Style.CHATML);
        check("detect llama3", ChatTemplate.detect(
                "{{ '<|start_header_id|>' + message['role'] + '<|end_header_id|>\\n\\n' }}") == ChatTemplate.Style.LLAMA3);
        check("detect null -> chatml", ChatTemplate.detect(null) == ChatTemplate.Style.CHATML);
        check("detect unknown -> chatml", ChatTemplate.detect("{{ messages }}") == ChatTemplate.Style.CHATML);
        String chatml = ChatTemplate.render(ChatTemplate.Style.CHATML, chat());
        check("chatml exact", chatml.equals("<|im_start|>system\nYou are Lily.<|im_end|>\n"
                + "<|im_start|>user\nhi<|im_end|>\n"
                + "<|im_start|>assistant\nHello, mortal.<|im_end|>\n"
                + "<|im_start|>user\nagain<|im_end|>\n"
                + "<|im_start|>assistant\n"));
        String l3 = ChatTemplate.render(ChatTemplate.Style.LLAMA3, chat());
        check("llama3 exact", l3.equals("<|start_header_id|>system<|end_header_id|>\n\nYou are Lily.<|eot_id|>"
                + "<|start_header_id|>user<|end_header_id|>\n\nhi<|eot_id|>"
                + "<|start_header_id|>assistant<|end_header_id|>\n\nHello, mortal.<|eot_id|>"
                + "<|start_header_id|>user<|end_header_id|>\n\nagain<|eot_id|>"
                + "<|start_header_id|>assistant<|end_header_id|>\n\n"));
        check("llama3: BOS left to the tokenizer", !l3.contains("<|begin_of_text|>"));
        for (ChatTemplate.Style s : ChatTemplate.Style.values()) {
            String sys = ChatTemplate.systemPrefix(s, chat());
            check(s + " system prefix is the prompt's start", sys != null && ChatTemplate.render(s, chat()).startsWith(sys));
        }
        List<String[]> noSys = chat().subList(1, 4);
        check("no system -> null prefix", ChatTemplate.systemPrefix(ChatTemplate.Style.CHATML, noSys) == null);
        check("odd role becomes user", ChatTemplate.turn(ChatTemplate.Style.CHATML, "tool", "x")
                .equals("<|im_start|>user\nx<|im_end|>\n"));
    }

    private static void testUtf8Stream() {
        byte[] devil = "a😈é".getBytes(StandardCharsets.UTF_8); // 1 + 4 + 2 bytes
        ChatTemplate.Utf8Stream s = new ChatTemplate.Utf8Stream();
        StringBuilder out = new StringBuilder();
        out.append(s.add(Arrays.copyOfRange(devil, 0, 3))); // "a" + half the emoji
        check("split emoji held back", out.toString().equals("a"));
        out.append(s.add(Arrays.copyOfRange(devil, 3, 6))); // rest of emoji + first byte of é
        check("emoji completed", out.toString().equals("a😈"));
        out.append(s.add(Arrays.copyOfRange(devil, 6, 7)));
        out.append(s.flush());
        check("whole text", out.toString().equals("a😈é"));
        check("complete len ascii", ChatTemplate.Utf8Stream.completeLength("abc".getBytes(StandardCharsets.UTF_8)) == 3);
    }

    private static void testSizing() {
        check("S23 Ultra: 5 threads on 8 cores", LlmConfig.threads(8) == 5);
        check("4 cores: 2 threads", LlmConfig.threads(4) == 2);
        long gb = 1_000_000_000L;
        long s23 = 11_200_000_000L; // 12 GB phone's reported total
        check("8B on 12 GB: ctx 4096", LlmConfig.contextFor(ModelDownload.LARGE.size, s23) == 4096);
        check("8B on 8 GB: ctx 2048", LlmConfig.contextFor(ModelDownload.LARGE.size, 7_400_000_000L) == 2048);
        check("8B fits 8 GB", !LlmConfig.tooBig(ModelDownload.LARGE.size, 7_400_000_000L));
        check("8B too big on 6 GB", LlmConfig.tooBig(ModelDownload.LARGE.size, 5_600_000_000L));
        check("3B fine on 6 GB", !LlmConfig.tooBig(ModelDownload.SMALL.size, 5_600_000_000L));
        check("unknown RAM: not refused", !LlmConfig.tooBig(ModelDownload.LARGE.size, 0)
                && LlmConfig.contextFor(gb, 0) == 2048);
    }
}
