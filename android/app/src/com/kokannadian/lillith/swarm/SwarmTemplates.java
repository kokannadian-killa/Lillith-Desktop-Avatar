package com.kokannadian.lillith.swarm;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Reusable swarm workflows ("templates"): one JSON file per template in {@code swarm/templates/}.
 * Format (shared with desktop later):
 * {"format":"lillith-swarm-template","version":1,"id":"...","name":"...","goal":"... {{key}} ...",
 *  "slots":[{"key":"...","label":"...","default":"..."}],"tasks":[{"title":"...","bot":"..."}],"created_ms":0}
 * A template holds only the goal, blanks and task titles/bots: never approvals, produced file
 * contents, results or absolute paths. Running one always starts a new run in a new folder, and
 * every file write or delete still needs a fresh approval card.
 */
final class SwarmTemplates {
    static final String FORMAT = "lillith-swarm-template";
    static final int VERSION = 1;
    static final int MAX_TEMPLATES = 50;
    static final int MAX_FILE_BYTES = 16 * 1024;
    static final int MAX_SLOTS = 8;
    static final int MAX_VALUE = 200;
    static final Pattern ID = Pattern.compile("[a-z0-9][a-z0-9_-]{0,40}");
    static final Pattern KEY = Pattern.compile("[a-z][a-z0-9_]{0,30}");
    private static final Pattern BLANK = Pattern.compile("\\{\\{\\s*([a-z][a-z0-9_]{0,30})\\s*\\}\\}");

    private SwarmTemplates() {}

    static final class Slot {
        String key, label, def;
        Slot(String key, String label, String def) {
            this.key = key;
            this.label = label;
            this.def = def == null ? "" : def;
        }
    }

    static final class Task {
        String title, bot;
        Task(String title, String bot) {
            this.title = title;
            this.bot = bot == null ? "" : bot;
        }
    }

    static final class Template {
        String id, name, goal;
        long createdMs;
        boolean starter;
        final List<Slot> slots = new ArrayList<>();
        final List<Task> tasks = new ArrayList<>();
    }

    static final class Bad extends Exception {
        Bad(String m) {
            super(m);
        }
    }

    // ---------- JSON ----------

    /** Minimal strict JSON reader (objects, arrays, strings, numbers, true/false/null). */
    static final class Json {
        private final String s;
        private int i;

        Json(String s) {
            this.s = s;
        }

        Object parse() throws Bad {
            Object v = value(0);
            ws();
            if (i != s.length()) throw new Bad("extra text after JSON");
            return v;
        }

        private void ws() {
            while (i < s.length() && (s.charAt(i) == ' ' || s.charAt(i) == '\n' || s.charAt(i) == '\r' || s.charAt(i) == '\t')) i++;
        }

        private Object value(int depth) throws Bad {
            if (depth > 16) throw new Bad("too deep");
            ws();
            if (i >= s.length()) throw new Bad("unexpected end");
            char c = s.charAt(i);
            if (c == '{') {
                i++;
                Map<String, Object> m = new LinkedHashMap<>();
                ws();
                if (i < s.length() && s.charAt(i) == '}') {
                    i++;
                    return m;
                }
                while (true) {
                    ws();
                    if (i >= s.length() || s.charAt(i) != '"') throw new Bad("expected key");
                    String k = string();
                    ws();
                    if (i >= s.length() || s.charAt(i) != ':') throw new Bad("expected :");
                    i++;
                    m.put(k, value(depth + 1));
                    ws();
                    if (i < s.length() && s.charAt(i) == ',') {
                        i++;
                        continue;
                    }
                    if (i < s.length() && s.charAt(i) == '}') {
                        i++;
                        return m;
                    }
                    throw new Bad("expected , or }");
                }
            }
            if (c == '[') {
                i++;
                List<Object> l = new ArrayList<>();
                ws();
                if (i < s.length() && s.charAt(i) == ']') {
                    i++;
                    return l;
                }
                while (true) {
                    l.add(value(depth + 1));
                    ws();
                    if (i < s.length() && s.charAt(i) == ',') {
                        i++;
                        continue;
                    }
                    if (i < s.length() && s.charAt(i) == ']') {
                        i++;
                        return l;
                    }
                    throw new Bad("expected , or ]");
                }
            }
            if (c == '"') return string();
            if (s.startsWith("true", i)) {
                i += 4;
                return Boolean.TRUE;
            }
            if (s.startsWith("false", i)) {
                i += 5;
                return Boolean.FALSE;
            }
            if (s.startsWith("null", i)) {
                i += 4;
                return null;
            }
            int st = i;
            while (i < s.length() && "+-0123456789.eE".indexOf(s.charAt(i)) >= 0) i++;
            if (st == i) throw new Bad("unexpected character");
            try {
                return Double.parseDouble(s.substring(st, i));
            } catch (NumberFormatException e) {
                throw new Bad("bad number");
            }
        }

        private String string() throws Bad {
            i++; // opening quote
            StringBuilder sb = new StringBuilder();
            while (i < s.length()) {
                char c = s.charAt(i++);
                if (c == '"') return sb.toString();
                if (c < 0x20) throw new Bad("control character in string");
                if (c != '\\') {
                    sb.append(c);
                    continue;
                }
                if (i >= s.length()) break;
                char e = s.charAt(i++);
                switch (e) {
                    case '"': sb.append('"'); break;
                    case '\\': sb.append('\\'); break;
                    case '/': sb.append('/'); break;
                    case 'b': sb.append('\b'); break;
                    case 'f': sb.append('\f'); break;
                    case 'n': sb.append('\n'); break;
                    case 'r': sb.append('\r'); break;
                    case 't': sb.append('\t'); break;
                    case 'u':
                        if (i + 4 > s.length()) throw new Bad("bad \\u");
                        try {
                            sb.append((char) Integer.parseInt(s.substring(i, i + 4), 16));
                        } catch (NumberFormatException x) {
                            throw new Bad("bad \\u");
                        }
                        i += 4;
                        break;
                    default: throw new Bad("bad escape");
                }
            }
            throw new Bad("unterminated string");
        }
    }

    static String quote(String s) {
        StringBuilder sb = new StringBuilder("\"");
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"': sb.append("\\\""); break;
                case '\\': sb.append("\\\\"); break;
                case '\n': sb.append("\\n"); break;
                case '\r': sb.append("\\r"); break;
                case '\t': sb.append("\\t"); break;
                default:
                    if (c < 0x20) sb.append(String.format("\\u%04x", (int) c));
                    else sb.append(c);
            }
        }
        return sb.append('"').toString();
    }

    static String toJson(Template t) {
        StringBuilder sb = new StringBuilder();
        sb.append("{\"format\":").append(quote(FORMAT)).append(",\"version\":").append(VERSION);
        sb.append(",\"id\":").append(quote(t.id));
        sb.append(",\"name\":").append(quote(t.name));
        sb.append(",\"goal\":").append(quote(t.goal));
        sb.append(",\"slots\":[");
        for (int i = 0; i < t.slots.size(); i++) {
            Slot s = t.slots.get(i);
            if (i > 0) sb.append(',');
            sb.append("{\"key\":").append(quote(s.key)).append(",\"label\":").append(quote(s.label))
                    .append(",\"default\":").append(quote(s.def)).append('}');
        }
        sb.append("],\"tasks\":[");
        for (int i = 0; i < t.tasks.size(); i++) {
            Task k = t.tasks.get(i);
            if (i > 0) sb.append(',');
            sb.append("{\"title\":").append(quote(k.title)).append(",\"bot\":").append(quote(k.bot)).append('}');
        }
        sb.append("],\"created_ms\":").append(t.createdMs).append("}\n");
        return sb.toString();
    }

    @SuppressWarnings("unchecked")
    static Template fromJson(String text) throws Bad {
        Object o = new Json(text).parse();
        if (!(o instanceof Map)) throw new Bad("not an object");
        Map<String, Object> m = (Map<String, Object>) o;
        if (!FORMAT.equals(m.get("format"))) throw new Bad("not a swarm template");
        Object v = m.get("version");
        if (!(v instanceof Double) || ((Double) v) != VERSION) throw new Bad("unknown version " + v);
        Template t = new Template();
        t.id = str(m.get("id"));
        if (t.id == null || !ID.matcher(t.id).matches()) throw new Bad("bad id");
        t.name = str(m.get("name"));
        t.goal = str(m.get("goal"));
        if (t.name == null || t.goal == null) throw new Bad("missing name or goal");
        Object c = m.get("created_ms");
        t.createdMs = c instanceof Double ? ((Double) c).longValue() : 0;
        Object sl = m.get("slots");
        if (sl instanceof List) {
            for (Object x : (List<Object>) sl) {
                if (!(x instanceof Map)) throw new Bad("bad slot");
                Map<String, Object> sm = (Map<String, Object>) x;
                String k = str(sm.get("key"));
                if (k == null || !KEY.matcher(k).matches()) throw new Bad("bad slot key");
                String label = str(sm.get("label"));
                t.slots.add(new Slot(k, label == null || label.isEmpty() ? k : label, str(sm.get("default"))));
                if (t.slots.size() > MAX_SLOTS) throw new Bad("too many blanks");
            }
        }
        Object ts = m.get("tasks");
        if (ts instanceof List) {
            for (Object x : (List<Object>) ts) {
                if (!(x instanceof Map)) throw new Bad("bad task");
                Map<String, Object> tm = (Map<String, Object>) x;
                String title = str(tm.get("title"));
                if (title == null || title.trim().isEmpty()) continue;
                t.tasks.add(new Task(title, str(tm.get("bot"))));
                if (t.tasks.size() > SwarmPlan.MAX_TASKS) throw new Bad("too many tasks");
            }
        }
        if (t.goal.length() > SwarmEngine.MAX_GOAL) throw new Bad("goal too long");
        return t;
    }

    private static String str(Object o) {
        return o instanceof String ? (String) o : null;
    }

    // ---------- blanks ----------

    static List<String> blanksIn(String text) {
        LinkedHashSet<String> out = new LinkedHashSet<>();
        if (text == null) return new ArrayList<>(out);
        Matcher m = BLANK.matcher(text);
        while (m.find()) out.add(m.group(1));
        return new ArrayList<>(out);
    }

    /**
     * Fills {{key}} blanks in one pass: inserted values are plain text and are never scanned again,
     * so a value like "{{other}}" stays as typed. Unknown blanks are left as they are.
     */
    static String fill(String text, Map<String, String> values) {
        if (text == null) return "";
        Matcher m = BLANK.matcher(text);
        // Built by hand: Matcher.appendReplacement drops a trailing backslash even from a quoted replacement.
        StringBuilder sb = new StringBuilder();
        int last = 0;
        while (m.find()) {
            sb.append(text, last, m.start());
            String v = values.get(m.group(1));
            sb.append(v == null ? m.group() : clean(v));
            last = m.end();
        }
        sb.append(text, last, text.length());
        return sb.toString();
    }

    static String clean(String v) {
        if (v == null) return "";
        String s = v.replaceAll("[\\p{Cntrl}]", " ").trim();
        return s.length() > MAX_VALUE ? s.substring(0, MAX_VALUE) : s;
    }

    /** Goal and tasks with blanks filled; tasks as {title, bot}. */
    static List<String[]> filledTasks(Template t, Map<String, String> values) {
        List<String[]> out = new ArrayList<>();
        for (Task k : t.tasks) out.add(new String[]{fill(k.title, values), k.bot});
        return out;
    }

    // ---------- saving from a finished run ----------

    /**
     * Makes a template from a finished job: its goal and task titles/bots. Absolute paths and
     * ".." in the goal or titles are replaced by a blank so no path is stored.
     */
    static Template fromRun(String name, String goal, List<SwarmEngine.Task> tasks, long now) {
        Template t = new Template();
        t.name = clean(name).isEmpty() ? "My workflow" : clean(name);
        t.id = newId(t.name, now);
        t.createdMs = now;
        LinkedHashSet<String> keys = new LinkedHashSet<>();
        t.goal = stripPaths(goal == null ? "" : goal, keys);
        for (SwarmEngine.Task k : tasks) {
            if (t.tasks.size() >= SwarmPlan.MAX_TASKS) break;
            t.tasks.add(new Task(stripPaths(k.title, keys), k.bot));
        }
        for (String k : blanksIn(t.goal)) keys.add(k);
        for (Task k : t.tasks) keys.addAll(blanksIn(k.title));
        for (String k : keys) {
            if (t.slots.size() >= MAX_SLOTS) break;
            t.slots.add(new Slot(k, k.replace('_', ' '), ""));
        }
        return t;
    }

    private static final Pattern ABS = Pattern.compile("(?<![A-Za-z0-9_])/[^\\s]+|[A-Za-z]:[^\\s]+");

    static String stripPaths(String s, LinkedHashSet<String> keys) {
        String out = ABS.matcher(s).replaceAll("{{path}}");
        out = out.replace("../", "{{path}}/");
        if (out.contains("{{path}}")) keys.add("path");
        return out;
    }

    static String newId(String name, long now) {
        String base = name.toLowerCase(java.util.Locale.ROOT).replaceAll("[^a-z0-9]+", "-").replaceAll("^-+|-+$", "");
        if (base.isEmpty()) base = "template";
        if (base.length() > 24) base = base.substring(0, 24).replaceAll("-+$", "");
        String id = base + "-" + Long.toString(Math.abs(now) % 1_000_000_000L, 36);
        return ID.matcher(id).matches() ? id : "template-" + Long.toString(now, 36);
    }

    // ---------- store ----------

    static final class Listing {
        final List<Template> templates = new ArrayList<>();
        final List<String> notes = new ArrayList<>();
    }

    static Listing list(File dir) {
        Listing l = new Listing();
        File[] fs = dir.listFiles((d, n) -> n.endsWith(".json"));
        if (fs == null) return l;
        TreeMap<String, File> sorted = new TreeMap<>();
        for (File f : fs) sorted.put(f.getName(), f);
        int skipped = 0;
        for (File f : sorted.values()) {
            try {
                if (!f.isFile() || Files.isSymbolicLink(f.toPath()) || f.length() > MAX_FILE_BYTES) throw new Bad("too big or not a file");
                Template t = fromJson(new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8));
                if (!(t.id + ".json").equals(f.getName())) throw new Bad("id doesn't match the file name");
                if (l.templates.size() >= MAX_TEMPLATES) {
                    skipped++;
                    continue;
                }
                l.templates.add(t);
            } catch (IOException | Bad | RuntimeException e) {
                skipped++;
            }
        }
        if (skipped > 0) l.notes.add(skipped + " template file" + (skipped == 1 ? " was" : "s were")
                + " skipped (damaged, unknown version or over the limit).");
        return l;
    }

    static void save(File dir, Template t) throws Bad {
        if (!ID.matcher(t.id).matches()) throw new Bad("bad id");
        File f = new File(dir, t.id + ".json");
        if (!f.exists()) {
            File[] fs = dir.listFiles((d, n) -> n.endsWith(".json"));
            if (fs != null && fs.length >= MAX_TEMPLATES) throw new Bad("You already have " + MAX_TEMPLATES + " templates. Delete one first.");
        }
        byte[] data = toJson(t).getBytes(StandardCharsets.UTF_8);
        if (data.length > MAX_FILE_BYTES) throw new Bad("template too big");
        try {
            SwarmEngine.atomicWrite(f, data);
        } catch (IOException e) {
            throw new Bad("couldn't save: " + e.getMessage());
        }
    }

    static boolean delete(File dir, String id) {
        if (!ID.matcher(id).matches()) return false;
        return new File(dir, id + ".json").delete();
    }

    static void rename(File dir, Template t, String name) throws Bad {
        String n = clean(name);
        if (n.isEmpty()) throw new Bad("Type a name first.");
        t.name = n;
        save(dir, t);
    }

    // ---------- starters ----------

    static List<Template> starters() {
        List<Template> out = new ArrayList<>();
        out.add(starter("starter-checklist", "Checklist", "Make a checklist for {{topic}}",
                new String[][]{{"topic", "Topic", "cleaning the kitchen"}},
                new String[][]{{"List the main steps for {{topic}}", "Nyx"}, {"Turn the steps into a short checklist file", "Raven"}}));
        out.add(starter("starter-packing", "Packing list", "Make a packing list for {{trip}} lasting {{days}} days",
                new String[][]{{"trip", "Trip", "a weekend camping trip"}, {"days", "Days", "2"}},
                new String[][]{{"List clothes and gear for {{trip}}", "Nyx"}, {"Group the packing list by bag for {{days}} days", "Raven"}}));
        out.add(starter("starter-message", "Message draft", "Write a short {{kind}} to {{recipient}} about {{topic}}",
                new String[][]{{"kind", "Kind (message, letter, email)", "friendly message"}, {"recipient", "To", "a friend"}, {"topic", "About", "meeting this weekend"}},
                new String[][]{{"Draft a short {{kind}} to {{recipient}} about {{topic}}", "Nyx"}, {"Write a polite shorter version of the draft", "Vesper"}}));
        out.add(starter("starter-readme", "Simple README", "Write a simple README for {{project}}",
                new String[][]{{"project", "Project", "my notes app"}},
                new String[][]{{"Describe what {{project}} does in a few sentences", "Nyx"}, {"List how to use {{project}} step by step", "Raven"},
                        {"Combine both into a README.md outline", "Vesper"}}));
        out.get(2).tasks.get(1).title = "Write a polite shorter version of the draft";
        return out;
    }

    private static Template starter(String id, String name, String goal, String[][] slots, String[][] tasks) {
        Template t = new Template();
        t.id = id;
        t.name = name;
        t.goal = goal;
        t.starter = true;
        for (String[] s : slots) t.slots.add(new Slot(s[0], s[1], s[2]));
        for (String[] k : tasks) t.tasks.add(new Task(k[0], k[1]));
        return t;
    }
}
