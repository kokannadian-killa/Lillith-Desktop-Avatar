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
            testModelConfig(tmp);
            testGgufName();
            testQaHarness(tmp);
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
        check("abliterated 8B pinned", ModelDownload.ABLITERATED.file.equals("Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf")
                && ModelDownload.ABLITERATED.size == 4_920_746_784L
                && ModelDownload.ABLITERATED.repo.equals("mradermacher/Dolphin3.0-Llama3.1-8B-abliterated-GGUF"));
        check("abliterated listed first (recommended default)", ModelDownload.ALL[0] == ModelDownload.ABLITERATED
                && ModelDownload.ALL.length == 3);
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
        System.arraycopy(new byte[]{'G', 'G', 'U', 'F', 3, 0, 0, 0}, 0, payload, 0, 8); // GGUF v3 magic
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

    private static void testModelConfig(File tmp) throws Exception {
        String persona = "You are Lily.\n- " + ModelConfig.HARD_LIMIT_RULE;
        ModelConfig d = ModelConfig.defaults(persona, "m.gguf");
        check("defaults valid", d.problems().isEmpty());
        check("defaults = desktop sampling", d.temperature == 0.95f && d.topP == 0.95f && d.repeatPenalty == 1.1f
                && d.maxTokens == 160 && d.ctx == 0 && d.threads == 0 && d.topK == 40);
        ModelConfig back = ModelConfig.parse(d.toText());
        check("round trip", back.toText().equals(d.toText()) && back.system.equals(persona) && back.from.equals("m.gguf"));
        String raw = "# x\nFROM a.gguf\nPARAMETER temperature 1.2\nPARAMETER top_k 0\nPARAMETER num_ctx 2048\n"
                + "SYSTEM \"\"\"line one\nline \"two\"\n\"\"\"\n";
        ModelConfig r = ModelConfig.parse(raw);
        check("raw parse", r.temperature == 1.2f && r.topK == 0 && r.ctx == 2048 && r.system.equals("line one\nline \"two\"\n"));
        String[] bad = {"PARAMETER temperature hot\nSYSTEM x", "PARAMETER mirostat 2\nSYSTEM x", "FOO bar\nSYSTEM x",
                "SYSTEM \"\"\"never closed", "PARAMETER top_p 0.9"};
        for (String b : bad) {
            try {
                ModelConfig.parse(b);
                check("parse rejects: " + b.split("\n")[0], false);
            } catch (ModelConfig.ParseError e) {
                check("parse rejects: " + b.split("\n")[0] + " (" + e.getMessage() + ")", true);
            }
        }
        ModelConfig v = d.copy();
        v.temperature = 3f; v.topP = 0f; v.topK = -1; v.repeatPenalty = 0.5f; v.ctx = 100; v.threads = 99; v.maxTokens = 5;
        check("validation catches all 7", v.problems().size() >= 7);
        ModelConfig tight = d.copy();
        tight.ctx = 512; tight.maxTokens = 400;
        check("max tokens must fit ctx", !tight.problems().isEmpty());
        ModelConfig e = d.copy();
        e.system = "   ";
        check("empty persona invalid", !e.problems().isEmpty());
        check("hard limit appended", ModelConfig.withHardLimit("Be mean.").endsWith("\n- " + ModelConfig.HARD_LIMIT_RULE));
        check("hard limit not doubled", ModelConfig.withHardLimit(persona).equals(persona));
        File rs = new File("../crates/lillith-setup/src/modelfile.rs");
        if (rs.isFile()) {
            String src = new String(Files.readAllBytes(rs.toPath()), StandardCharsets.UTF_8);
            java.util.regex.Matcher hm = java.util.regex.Pattern.compile("HARD_LIMIT_RULE: &str = \"([^\"]+)\"").matcher(src);
            check("hard limit = desktop HARD_LIMIT_RULE word for word", hm.find() && hm.group(1).equals(ModelConfig.HARD_LIMIT_RULE));
            check("default persona carries the hard limit", src.contains("- " + ModelConfig.HARD_LIMIT_RULE));
        } else {
            check("modelfile.rs found for the hard-limit check", false);
        }
        File dir = new File(tmp, "cfg");
        ModelConfig s = d.copy();
        s.system = "Custom persona without the rule";
        s.temperature = 0.7f;
        s.save(dir);
        ModelConfig l = ModelConfig.load(dir);
        check("saved to active.modelfile", new File(dir, "active.modelfile").isFile() && l != null && l.temperature == 0.7f);
        check("saved persona keeps the hard limit", l != null && l.system.contains(ModelConfig.HARD_LIMIT_RULE));
        ModelConfig inv = d.copy();
        inv.topP = 5f;
        try {
            inv.save(dir);
            check("invalid save refused", false);
        } catch (IOException ex) {
            check("invalid save refused", ModelConfig.load(dir).temperature == 0.7f);
        }
        Files.write(new File(dir, "active.modelfile").toPath(), "garbage".getBytes(StandardCharsets.UTF_8));
        check("corrupt file -> null (defaults)", ModelConfig.load(dir) == null);
        check("auto ctx/threads", d.effectiveCtx(ModelDownload.ABLITERATED.size, 11_200_000_000L) == 4096
                && d.effectiveThreads(8) == 5);
        ModelConfig fixed = d.copy();
        fixed.ctx = 3072; fixed.threads = 4;
        check("explicit ctx/threads", fixed.effectiveCtx(1, 1) == 3072 && fixed.effectiveThreads(8) == 4);
    }

    private static void testGgufName() {
        check("plain name", "foo.gguf".equals(ModelConfig.ggufName("foo.gguf")));
        check("foo.gguf (1)", "foo-1.gguf".equals(ModelConfig.ggufName("foo.gguf (1)")));
        check("foo (2).gguf", "foo-2.gguf".equals(ModelConfig.ggufName("foo (2).gguf")));
        check("upper case", "Foo.gguf".equals(ModelConfig.ggufName("Foo.GGUF")));
        check("spaces sanitized", "my_model.gguf".equals(ModelConfig.ggufName("my model.gguf")));
        check("not gguf", ModelConfig.ggufName("foo.bin") == null && ModelConfig.ggufName(".gguf") == null
                && ModelConfig.ggufName(null) == null);
        check("path tricks sanitized", !ModelConfig.ggufName("../../x.gguf").contains("/"));
    }

    /**
     * QA's loopback fake model host (crates/lillith-setup/examples/gguf_test_server.rs):
     * run when GGUF_TEST_SERVER points at the built binary.
     */
    private static void testQaHarness(File tmp) throws Exception {
        String bin = System.getenv("GGUF_TEST_SERVER");
        if (bin == null || bin.isEmpty()) {
            System.out.println("  skip QA harness (set GGUF_TEST_SERVER to the gguf_test_server binary)");
            return;
        }
        Process p = new ProcessBuilder(bin, "3000000", "--drop-next", "2@700000").redirectErrorStream(true).start();
        try {
            String line = new java.io.BufferedReader(new java.io.InputStreamReader(p.getInputStream(),
                    StandardCharsets.UTF_8)).readLine();
            java.util.regex.Matcher pm = java.util.regex.Pattern.compile("\"port\":(\\d+).*\"size\":(\\d+).*\"sha256\":\"([0-9a-f]{64})\"")
                    .matcher(line == null ? "" : line);
            check("QA server started", pm.find());
            String base = "http://127.0.0.1:" + pm.group(1);
            long size = Long.parseLong(pm.group(2));
            String sha = pm.group(3);
            ClipPack.testAllowLoopback = true;
            ClipPack.readTimeoutMs = 3000;
            boolean[] cancel = {false};
            ClipPack.Progress quiet = (w, d, t) -> { };
            File dir = new File(tmp, "qa");
            String rev = "0123456789abcdef0123456789abcdef01234567";
            ModelDownload.Model good = new ModelDownload.Model("qa", "QA", "o/m", rev, "model.gguf", size, sha, 4, "qa");
            good.fixedUrl = base + "/model.gguf";
            File got = ModelDownload.download(dir, good, Long.MAX_VALUE, quiet, cancel);
            check("QA: download through 2 scripted drops", got.length() == size);
            check("QA: verified", ModelDownload.isGguf(got));
            check("delete", got.delete());
            ModelDownload.Model viaRedirect = new ModelDownload.Model("qr", "QR", "o/m", rev, "r.gguf", size, sha, 4, "qa");
            viaRedirect.fixedUrl = base + "/redirect";
            check("QA: redirect to the same loopback host ok",
                    ModelDownload.download(dir, viaRedirect, Long.MAX_VALUE, quiet, cancel).length() == size);
            String[][] fatal = {{"/corrupt.gguf", "SHA-256"}, {"/notgguf.gguf", ""}, {"/redirect-offsite", "unexpected download host"}};
            for (String[] f : fatal) {
                ModelDownload.Model m = new ModelDownload.Model("qf", "QF", "o/m", rev, "f.gguf", size, sha, 4, "qa");
                m.fixedUrl = base + f[0];
                try {
                    ModelDownload.download(dir, m, Long.MAX_VALUE, quiet, cancel);
                    check("QA: " + f[0] + " refused", false);
                } catch (IOException e) {
                    check("QA: " + f[0] + " refused (" + e.getMessage() + ")", ClipPack.isFatal(e)
                            && e.getMessage().contains(f[1]) && !ModelDownload.file(dir, m).exists());
                }
            }
            ModelDownload.Model huge = new ModelDownload.Model("qh", "QH", "o/m", rev, "h.gguf", 1L << 40, sha, 4, "qa");
            huge.fixedUrl = base + "/huge.gguf";
            try {
                ModelDownload.download(dir, huge, dir.getUsableSpace(), quiet, cancel);
                check("QA: huge refused", false);
            } catch (IOException e) {
                check("QA: huge refused before download", ClipPack.isFatal(e) && e.getMessage().contains("free storage"));
            }
        } finally {
            ClipPack.testAllowLoopback = false;
            ClipPack.readTimeoutMs = 60_000;
            p.destroy();
        }
    }

    private static void testSizing() {
        check("S23 Ultra: 4 perf threads on 8 cores", LlmConfig.threads(8) == 4);
        check("4 cores: 2 threads", LlmConfig.threads(4) == 2);
        long gb = 1_000_000_000L;
        long s23 = 11_200_000_000L; // 12 GB phone's reported total
        check("8B on 12 GB: ctx 2048 (matches PromptBudget)", LlmConfig.contextFor(ModelDownload.LARGE.size, s23) == 2048);
        check("8B on 8 GB: ctx 2048", LlmConfig.contextFor(ModelDownload.LARGE.size, 7_400_000_000L) == 2048);
        check("8B fits 8 GB", !LlmConfig.tooBig(ModelDownload.LARGE.size, 7_400_000_000L));
        check("8B too big on 6 GB", LlmConfig.tooBig(ModelDownload.LARGE.size, 5_600_000_000L));
        check("3B fine on 6 GB", !LlmConfig.tooBig(ModelDownload.SMALL.size, 5_600_000_000L));
        check("unknown RAM: not refused", !LlmConfig.tooBig(ModelDownload.LARGE.size, 0)
                && LlmConfig.contextFor(gb, 0) == 2048);
    }
}
