package com.kokannadian.lillith;

import android.content.Context;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * The chat model's "Model file" (Ollama-Modelfile style, plain Java,
 * host-tested): persona / system prompt plus sampling and runtime settings.
 * The active one is {@code models/active.modelfile}; chat reads it on every
 * start and before every reply, and reloads the model when ctx or threads
 * change. The persona always keeps Lily's hard limit (adults only): it is
 * appended when an edit drops it, like the desktop's with_hard_limit.
 *
 * <pre>
 * # Lillith model file
 * FROM Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf
 * PARAMETER temperature 0.95
 * PARAMETER top_p 0.95
 * PARAMETER top_k 40
 * PARAMETER repeat_penalty 1.1
 * PARAMETER num_ctx 0          (0 = auto by RAM)
 * PARAMETER num_thread 0       (0 = auto: big cores)
 * PARAMETER num_predict 160
 * SYSTEM """..."""
 * </pre>
 */
final class ModelConfig {
    static final String FILE_NAME = "active.modelfile";
    /** Same words as lillith-setup modelfile::HARD_LIMIT_RULE (persona.rs tests keep them in the prompt). */
    static final String HARD_LIMIT_RULE = "Hard limit: you are an adult and so is everyone you touch. "
            + "Never sexualize minors or anyone who seems young, and no age-play.";

    String from = "";
    String system = "";
    float temperature = 0.95f;
    float topP = 0.95f;
    int topK = 40;
    float repeatPenalty = 1.1f;
    int ctx = 0;
    int threads = 0;
    int maxTokens = 160;

    /** Defaults: Lily's persona (from the engine) and the desktop Modelfile's sampling. */
    static ModelConfig defaults(String persona, String modelFile) {
        ModelConfig c = new ModelConfig();
        c.system = withHardLimit(persona == null ? "" : persona);
        c.from = modelFile == null ? "" : modelFile;
        return c;
    }

    ModelConfig copy() {
        ModelConfig c = new ModelConfig();
        c.from = from;
        c.system = system;
        c.temperature = temperature;
        c.topP = topP;
        c.topK = topK;
        c.repeatPenalty = repeatPenalty;
        c.ctx = ctx;
        c.threads = threads;
        c.maxTokens = maxTokens;
        return c;
    }

    /** {@code prompt} with the hard-limit rule appended unless it already has it. Never weakens anything. */
    static String withHardLimit(String prompt) {
        if (prompt.contains(HARD_LIMIT_RULE)) return prompt;
        String p = prompt.replaceAll("\\s+$", "");
        return p.isEmpty() ? "- " + HARD_LIMIT_RULE : p + "\n- " + HARD_LIMIT_RULE;
    }

    /** Problems with the values, in words (empty = valid). */
    List<String> problems() {
        List<String> p = new ArrayList<>();
        if (system.trim().isEmpty()) p.add("The persona / system prompt is empty.");
        if (system.length() > 24_000) p.add("The persona is too long (max 24000 characters).");
        if (system.contains("\"\"\"")) p.add("The persona can't contain three double quotes in a row (\"\"\").");
        if (!(temperature >= 0f && temperature <= 2f)) p.add("temperature must be 0 to 2.");
        if (!(topP > 0f && topP <= 1f)) p.add("top_p must be above 0 and at most 1.");
        if (topK < 0 || topK > 500) p.add("top_k must be 0 (off) to 500.");
        if (!(repeatPenalty >= 1f && repeatPenalty <= 2f)) p.add("repeat_penalty must be 1.0 to 2.0.");
        if (ctx != 0 && (ctx < 512 || ctx > 16384)) p.add("ctx size must be 0 (auto) or 512 to 16384.");
        if (threads < 0 || threads > 16) p.add("threads must be 0 (auto) to 16.");
        if (maxTokens < 16 || maxTokens > 2048) p.add("max tokens must be 16 to 2048.");
        if (ctx != 0 && maxTokens + 256 > ctx) p.add("max tokens must leave room in ctx (max tokens + 256 <= ctx).");
        return p;
    }

    private static String num(float f) {
        String s = String.format(Locale.US, "%.3f", f);
        s = s.replaceAll("0+$", "");
        return s.endsWith(".") ? s + "0" : s;
    }

    /** The Modelfile text. */
    String toText() {
        StringBuilder b = new StringBuilder("# Lillith model file (edit in the app: Chat > Settings)\n");
        if (!from.isEmpty()) b.append("FROM ").append(from).append('\n');
        b.append("PARAMETER temperature ").append(num(temperature)).append('\n');
        b.append("PARAMETER top_p ").append(num(topP)).append('\n');
        b.append("PARAMETER top_k ").append(topK).append('\n');
        b.append("PARAMETER repeat_penalty ").append(num(repeatPenalty)).append('\n');
        b.append("PARAMETER num_ctx ").append(ctx).append("\n");
        b.append("PARAMETER num_thread ").append(threads).append("\n");
        b.append("PARAMETER num_predict ").append(maxTokens).append('\n');
        b.append("SYSTEM \"\"\"").append(system).append("\"\"\"\n");
        return b.toString();
    }

    /** Thrown by {@link #parse} with a line number and what's wrong. */
    static final class ParseError extends Exception {
        ParseError(String m) {
            super(m);
        }
    }

    /** Parses Modelfile text (FROM / PARAMETER / SYSTEM; # comments). Unknown lines are errors. */
    static ModelConfig parse(String text) throws ParseError {
        ModelConfig c = new ModelConfig();
        c.system = "";
        String[] lines = text.replace("\r\n", "\n").split("\n", -1);
        boolean sawSystem = false;
        for (int i = 0; i < lines.length; i++) {
            String raw = lines[i];
            String l = raw.trim();
            int ln = i + 1;
            if (l.isEmpty() || l.startsWith("#")) continue;
            String[] kw = l.split("\\s+", 2);
            String key = kw[0].toUpperCase(Locale.ROOT);
            String rest = kw.length > 1 ? kw[1] : "";
            switch (key) {
                case "FROM":
                    c.from = rest.trim();
                    break;
                case "PARAMETER": {
                    String[] kv = rest.trim().split("\\s+");
                    if (kv.length != 2) throw new ParseError("line " + ln + ": PARAMETER needs a name and a value");
                    try {
                        switch (kv[0].toLowerCase(Locale.ROOT)) {
                            case "temperature": c.temperature = Float.parseFloat(kv[1]); break;
                            case "top_p": c.topP = Float.parseFloat(kv[1]); break;
                            case "top_k": c.topK = Integer.parseInt(kv[1]); break;
                            case "repeat_penalty": c.repeatPenalty = Float.parseFloat(kv[1]); break;
                            case "num_ctx": c.ctx = Integer.parseInt(kv[1]); break;
                            case "num_thread": c.threads = Integer.parseInt(kv[1]); break;
                            case "num_predict": c.maxTokens = Integer.parseInt(kv[1]); break;
                            default: throw new ParseError("line " + ln + ": unknown PARAMETER " + kv[0]);
                        }
                    } catch (NumberFormatException e) {
                        throw new ParseError("line " + ln + ": " + kv[0] + " needs a number, not " + kv[1]);
                    }
                    break;
                }
                case "SYSTEM": {
                    String r = rest.trim();
                    if (r.startsWith("\"\"\"")) {
                        StringBuilder sb = new StringBuilder();
                        String body = r.substring(3);
                        int end = body.indexOf("\"\"\"");
                        if (end >= 0) {
                            sb.append(body, 0, end);
                        } else {
                            sb.append(body);
                            boolean closed = false;
                            while (++i < lines.length) {
                                int e = lines[i].indexOf("\"\"\"");
                                sb.append('\n');
                                if (e >= 0) {
                                    sb.append(lines[i], 0, e);
                                    closed = true;
                                    break;
                                }
                                sb.append(lines[i]);
                            }
                            if (!closed) throw new ParseError("line " + ln + ": SYSTEM \"\"\" is never closed");
                        }
                        c.system = sb.toString();
                    } else {
                        c.system = r;
                    }
                    sawSystem = true;
                    break;
                }
                default:
                    throw new ParseError("line " + ln + ": unknown instruction " + kw[0]);
            }
        }
        if (!sawSystem) throw new ParseError("no SYSTEM persona");
        return c;
    }

    /** The app's external files dir models/ (visible in a file manager); internal if none. */
    static File modelsDir(Context c) {
        File ext = c.getExternalFilesDir(null);
        return new File(ext != null ? ext : c.getFilesDir(), "models");
    }

    /** The active model file, or the defaults (Lily's persona, desktop sampling) when none is saved. */
    static ModelConfig active(Context c) {
        ModelConfig m = load(modelsDir(c));
        if (m != null) return m;
        String path = Prefs.modelPath(c);
        return defaults(new String(NativeEngine.nSystemPrompt(), StandardCharsets.UTF_8),
                path == null ? "" : new File(path).getName());
    }

    /** The file next to the models. */
    static File file(File modelsDir) {
        return new File(modelsDir, FILE_NAME);
    }

    /** Reads the active model file; null if missing or unreadable/invalid (callers fall back to defaults). */
    static ModelConfig load(File modelsDir) {
        File f = file(modelsDir);
        if (!f.isFile()) return null;
        try {
            ModelConfig c = parse(new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8));
            c.system = withHardLimit(c.system);
            return c.problems().isEmpty() ? c : null;
        } catch (IOException | ParseError e) {
            return null;
        }
    }

    /** Validates (hard limit re-added), then writes atomically (.tmp + rename). */
    void save(File modelsDir) throws IOException {
        system = withHardLimit(system);
        List<String> p = problems();
        if (!p.isEmpty()) throw new IOException(p.get(0));
        if (!modelsDir.isDirectory() && !modelsDir.mkdirs() && !modelsDir.isDirectory()) {
            throw new IOException("can't create " + modelsDir);
        }
        File tmp = new File(modelsDir, FILE_NAME + ".tmp");
        try (FileOutputStream os = new FileOutputStream(tmp)) {
            os.write(toText().getBytes(StandardCharsets.UTF_8));
            os.getFD().sync();
        }
        File f = file(modelsDir);
        if (!tmp.renameTo(f)) {
            //noinspection ResultOfMethodCallIgnored
            f.delete();
            if (!tmp.renameTo(f)) throw new IOException("can't save " + f);
        }
    }

    /** Effective context: the file's, or auto by RAM. */
    int effectiveCtx(long modelBytes, long totalRam) {
        return ctx > 0 ? ctx : LlmConfig.contextFor(modelBytes, totalRam);
    }

    int effectiveThreads(int cores) {
        return threads > 0 ? Math.min(threads, Math.max(1, cores)) : LlmConfig.threads(cores);
    }

    /**
     * The file name to store a picked model under, or null if it isn't a GGUF.
     * Accepts names file managers decorate, like "foo.gguf (1)" or
     * "foo (1).gguf", as "foo-1.gguf".
     */
    static String ggufName(String display) {
        if (display == null) return null;
        String n = display.trim();
        java.util.regex.Matcher m = java.util.regex.Pattern
                .compile("(?i)^(.+?)\\.gguf\\s*\\((\\d+)\\)$").matcher(n);
        if (m.matches()) n = m.group(1) + "-" + m.group(2) + ".gguf";
        m = java.util.regex.Pattern.compile("(?i)^(.+?)\\s*\\((\\d+)\\)\\.gguf$").matcher(n);
        if (m.matches()) n = m.group(1) + "-" + m.group(2) + ".gguf";
        if (!n.toLowerCase(java.util.Locale.ROOT).endsWith(".gguf") || n.length() <= 5) return null;
        return n.substring(0, n.length() - 5).replaceAll("[^A-Za-z0-9._-]", "_") + ".gguf";
    }
}
