package com.kokannadian.lillith.chat;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.AtomicMoveNotSupportedException;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Lily's chats, kept only on this phone. One JSON file per conversation in a
 * private directory ({@code chats/<id>.json}) plus a tiny {@code current} pointer.
 *
 * <ul>
 *   <li>Local only: plain files, no network, no sharing. The directory is meant to be
 *       {@code getNoBackupFilesDir()}, which backup and device transfer skip.</li>
 *   <li>Crash-safe: every save writes {@code <id>.json.tmp}, fsyncs it, then renames it
 *       over the real file, so a crash leaves either the old or the new file, never half.</li>
 *   <li>Nothing is ever deleted or trimmed. "New chat" archives the old one (it stays in
 *       the list). A file that is empty or won't parse is renamed to
 *       {@code <id>.json.bad-<time>} and the chat starts fresh; the bad file is kept.</li>
 *   <li>A conversation file is only created with its first message, so tapping New chat
 *       on an empty chat doesn't pile up empty files.</li>
 * </ul>
 *
 * Pure Java (no Android classes) so the host tests can run it. Thread-safe.
 */
public final class ChatStore {
    /** One line of conversation. {@code role} is "user" or "assistant". */
    public static final class Message {
        public final String role;
        public final String text;
        public final long time;

        public Message(String role, String text, long time) {
            this.role = role;
            this.text = text;
            this.time = time;
        }
    }

    /** A conversation. Treat as read-only outside the store. */
    public static final class Chat {
        public final String id;
        public final long created;
        public long updated;
        public boolean archived;
        public final List<Message> messages = new ArrayList<>();

        Chat(String id, long created) {
            this.id = id;
            this.created = created;
            this.updated = created;
        }

        /** First thing Ko said, shortened; "New chat" while empty. */
        public String title() {
            for (Message m : messages) {
                if ("user".equals(m.role)) {
                    String t = m.text.replaceAll("\\s+", " ").trim();
                    if (t.isEmpty()) continue;
                    return t.length() <= 48 ? t : t.substring(0, 47) + "\u2026";
                }
            }
            return "New chat";
        }
    }

    /** What the history list shows. */
    public static final class Summary {
        public final String id;
        public final String title;
        public final long created;
        public final long updated;
        public final int messages;
        public final boolean current;

        Summary(Chat c, boolean current) {
            this.id = c.id;
            this.title = c.title();
            this.created = c.created;
            this.updated = c.updated;
            this.messages = c.messages.size();
            this.current = current;
        }
    }

    private static final String EXT = ".json";
    private final File dir;
    private final File pointer;
    private Chat current; // null until loaded
    private long lastId;

    public ChatStore(File root) {
        this.dir = new File(root, "chats");
        this.pointer = new File(root, "current");
    }

    // ---- reading -------------------------------------------------------------------------

    /** The conversation to show on open: the saved current one, else the newest, else a fresh empty one. */
    public synchronized Chat current() {
        if (current != null) return current;
        Chat c = null;
        String id = readPointer();
        if (id != null) c = load(id);
        if (c == null) {
            for (Summary s : list()) { // pointer missing or its file was bad: fall back to newest good chat
                c = load(s.id);
                if (c != null) break;
            }
        }
        if (c == null) c = fresh();
        c.archived = false; // whatever is open is the live one (saved on its next message)
        current = c;
        return c;
    }

    /** All saved conversations, newest first (a fresh unsaved one is not listed). Bad files are set aside. */
    public synchronized List<Summary> list() {
        List<Summary> out = new ArrayList<>();
        File[] fs = dir.listFiles();
        if (fs == null) return out;
        String cur = current != null ? current.id : readPointer();
        for (File f : fs) {
            String n = f.getName();
            if (!f.isFile() || !n.endsWith(EXT)) continue;
            String id = n.substring(0, n.length() - EXT.length());
            if (!validId(id)) continue;
            Chat c = (current != null && current.id.equals(id)) ? current : load(id);
            if (c != null) out.add(new Summary(c, id.equals(cur)));
        }
        Collections.sort(out, new Comparator<Summary>() {
            @Override
            public int compare(Summary a, Summary b) {
                return Long.compare(b.updated, a.updated);
            }
        });
        return out;
    }

    /** One saved conversation by id, or null. A bad file is set aside and null returned. */
    public synchronized Chat read(String id) {
        if (current != null && current.id.equals(id)) return current;
        return load(id);
    }

    /** Files that were set aside as unreadable (kept, never deleted). */
    public synchronized List<File> setAside() {
        List<File> out = new ArrayList<>();
        File[] fs = dir.listFiles();
        if (fs != null) for (File f : fs) if (f.getName().contains(".bad-")) out.add(f);
        Collections.sort(out);
        return out;
    }

    // ---- writing -------------------------------------------------------------------------

    /** Adds a line to the current conversation and saves it before returning. */
    public synchronized void append(String role, String text) throws IOException {
        Chat c = current();
        long now = System.currentTimeMillis();
        c.messages.add(new Message(role, text, now));
        c.updated = now;
        save(c);
        writePointer(c.id);
    }

    /**
     * Starts a fresh conversation and archives the old one. Does nothing (returns the
     * current chat) when the current chat is still empty.
     */
    public synchronized Chat newChat() throws IOException {
        Chat old = current();
        if (old.messages.isEmpty()) return old;
        old.archived = true;
        save(old);
        current = fresh();
        return current;
    }

    /** Makes a saved conversation the current one (the one that was open is archived, not lost). */
    public synchronized Chat open(String id) throws IOException {
        Chat old = current();
        if (old.id.equals(id)) return old;
        Chat c = load(id);
        if (c == null) throw new IOException("chat not found: " + id);
        if (!old.messages.isEmpty()) {
            old.archived = true;
            save(old);
        }
        c.archived = false;
        save(c);
        current = c;
        writePointer(c.id);
        return c;
    }

    // ---- files ---------------------------------------------------------------------------

    private Chat fresh() {
        long now = System.currentTimeMillis();
        if (now <= lastId) now = lastId + 1; // unique, ordered ids even within a millisecond
        lastId = now;
        return new Chat(String.format("%013d", now), now);
    }

    private static boolean validId(String id) {
        return id != null && id.matches("[0-9]{13,20}");
    }

    private void save(Chat c) throws IOException {
        Map<String, Object> o = new LinkedHashMap<>();
        o.put("v", 1L);
        o.put("id", c.id);
        o.put("created", c.created);
        o.put("updated", c.updated);
        o.put("archived", c.archived);
        List<Object> ms = new ArrayList<>();
        for (Message m : c.messages) {
            Map<String, Object> mo = new LinkedHashMap<>();
            mo.put("role", m.role);
            mo.put("text", m.text);
            mo.put("time", m.time);
            ms.add(mo);
        }
        o.put("messages", ms);
        writeAtomic(new File(dir, c.id + EXT), Json.write(o, true).getBytes(StandardCharsets.UTF_8));
    }

    private Chat load(String id) {
        if (!validId(id)) return null;
        File f = new File(dir, id + EXT);
        if (!f.isFile()) return null;
        try {
            byte[] b = Files.readAllBytes(f.toPath());
            if (b.length == 0) throw new IOException("empty");
            Object o = Json.parse(new String(b, StandardCharsets.UTF_8));
            if (!(o instanceof Map)) throw new IOException("not an object");
            Map<?, ?> m = (Map<?, ?>) o;
            if (!id.equals(m.get("id"))) throw new IOException("id mismatch");
            Chat c = new Chat(id, num(m.get("created")));
            c.updated = num(m.get("updated"));
            c.archived = Boolean.TRUE.equals(m.get("archived"));
            Object ms = m.get("messages");
            if (!(ms instanceof List)) throw new IOException("no messages");
            for (Object e : (List<?>) ms) {
                Map<?, ?> mm = (Map<?, ?>) e;
                Object role = mm.get("role"), text = mm.get("text");
                if (!(role instanceof String) || !(text instanceof String)) throw new IOException("bad message");
                c.messages.add(new Message((String) role, (String) text, num(mm.get("time"))));
            }
            return c;
        } catch (IOException | RuntimeException e) {
            setAside(f);
            return null;
        }
    }

    private static long num(Object o) throws IOException {
        if (o instanceof Long) return (Long) o;
        if (o instanceof Double) return (long) (double) (Double) o;
        throw new IOException("bad number");
    }

    /** Renames a bad file out of the way (never deletes it). */
    private void setAside(File f) {
        File to = new File(f.getParentFile(), f.getName() + ".bad-" + System.currentTimeMillis());
        for (int i = 1; to.exists(); i++) to = new File(f.getParentFile(), f.getName() + ".bad-" + System.currentTimeMillis() + "-" + i);
        //noinspection ResultOfMethodCallIgnored
        f.renameTo(to);
    }

    private String readPointer() {
        try {
            if (!pointer.isFile()) return null;
            String s = new String(Files.readAllBytes(pointer.toPath()), StandardCharsets.UTF_8).trim();
            return validId(s) ? s : null;
        } catch (IOException e) {
            return null;
        }
    }

    private void writePointer(String id) throws IOException {
        writeAtomic(pointer, id.getBytes(StandardCharsets.UTF_8));
    }

    /** temp file in the same folder, fsync, then rename over the target. */
    static void writeAtomic(File target, byte[] data) throws IOException {
        File parent = target.getParentFile();
        if (parent != null && !parent.isDirectory() && !parent.mkdirs() && !parent.isDirectory()) {
            throw new IOException("can't create " + parent);
        }
        File tmp = new File(parent, target.getName() + ".tmp");
        try (FileOutputStream out = new FileOutputStream(tmp)) {
            out.write(data);
            out.flush();
            out.getFD().sync();
        }
        try {
            Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
        } catch (AtomicMoveNotSupportedException e) {
            Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING);
        }
    }
}
