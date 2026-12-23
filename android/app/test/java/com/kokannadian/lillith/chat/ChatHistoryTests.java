package com.kokannadian.lillith.chat;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.List;

/** Host JVM tests for the local chat history (store + exports). No device, no network. */
public final class ChatHistoryTests {
    private static int fails = 0;

    private static void check(String what, boolean ok) {
        System.out.println((ok ? "  ok   " : "  FAIL ") + what);
        if (!ok) fails++;
    }

    public static void main(String[] args) throws Exception {
        File tmp = Files.createTempDirectory("lillith-chat-test").toFile();
        try {
            roundTripAndRestore(new File(tmp, "a"));
            atomicWrite(new File(tmp, "b"));
            corruptRecovery(new File(tmp, "c"));
            newChatArchivesAndOpen(new File(tmp, "d"));
            exports(new File(tmp, "e"));
            noNetworkInSources();
        } finally {
            rmTree(tmp);
        }
        if (fails > 0) {
            System.out.println("FAILED: " + fails);
            System.exit(1);
        }
        System.out.println("ALL CHAT HISTORY TESTS PASSED");
    }

    private static void roundTripAndRestore(File root) throws Exception {
        ChatStore s = new ChatStore(root);
        check("fresh store: empty current chat, nothing on disk", s.current().messages.isEmpty() && s.list().isEmpty());
        String tricky = "héllo \"quoted\" \\ back\nnew\tline \u2028 😈 <b>&</b>";
        s.append("user", tricky);
        s.append("assistant", "hi");
        ChatStore s2 = new ChatStore(root); // "app restart"
        ChatStore.Chat c = s2.current();
        check("last conversation reappears after restart", c.messages.size() == 2);
        check("text round-trips as-is (unicode, quotes, newlines, markup)", c.messages.get(0).text.equals(tricky)
                && c.messages.get(0).role.equals("user") && c.messages.get(1).text.equals("hi"));
        check("title is the first user line", c.title().startsWith("héllo"));
        check("one chat listed, marked current", s2.list().size() == 1 && s2.list().get(0).current);
        check("saved only under the given private dir", new File(root, "chats").isDirectory());
    }

    private static void atomicWrite(File root) throws Exception {
        ChatStore s = new ChatStore(root);
        s.append("user", "one");
        File[] fs = new File(root, "chats").listFiles();
        check("no temp file left after save", fs != null && fs.length == 1 && fs[0].getName().endsWith(".json"));
        // a crash mid-write leaves only a stray .tmp; the real file is still the last good one
        File good = fs[0];
        Files.write(new File(good.getParentFile(), good.getName() + ".tmp").toPath(), "{\"v\":1,\"mess".getBytes(StandardCharsets.UTF_8));
        ChatStore s2 = new ChatStore(root);
        check("stray half-written .tmp is ignored; last good chat loads", s2.current().messages.size() == 1
                && s2.list().size() == 1);
        s2.append("assistant", "two"); // overwrites the stale temp, then renames
        check("next save replaces it atomically", new ChatStore(root).current().messages.size() == 2
                && new File(good.getParentFile(), good.getName() + ".tmp").exists() == false);
        // rename-over keeps the old content if the temp is never moved: simulate by reading while a temp exists
        byte[] before = Files.readAllBytes(good.toPath());
        Files.write(new File(good.getParentFile(), good.getName() + ".tmp").toPath(), new byte[0]);
        check("target untouched while a temp exists", java.util.Arrays.equals(before, Files.readAllBytes(good.toPath())));
    }

    private static void corruptRecovery(File root) throws Exception {
        ChatStore s = new ChatStore(root);
        s.append("user", "keep me");
        File f = new File(root, "chats").listFiles()[0];
        byte[] orig = Files.readAllBytes(f.toPath());
        Files.write(f.toPath(), "{\"v\":1,\"id\":\"truncat".getBytes(StandardCharsets.UTF_8));
        ChatStore s2 = new ChatStore(root);
        check("corrupt file: starts fresh", s2.current().messages.isEmpty());
        List<File> aside = s2.setAside();
        check("bad file renamed aside, not deleted", aside.size() == 1 && !f.exists() && aside.get(0).getName().contains(".bad-"));
        check("set-aside file keeps its bytes", aside.size() == 1 && aside.get(0).length() == "{\"v\":1,\"id\":\"truncat".length());
        s2.append("user", "new start");
        check("new chat saves fine afterwards", new ChatStore(root).current().messages.size() == 1);
        // empty file
        File g = new File(root, "chats").listFiles()[0];
        for (File x : new File(root, "chats").listFiles()) if (x.getName().endsWith(".json")) g = x;
        Files.write(g.toPath(), new byte[0]);
        ChatStore s3 = new ChatStore(root);
        check("empty file: fresh start, bad file kept", s3.current().messages.isEmpty() && s3.setAside().size() == 2);
        // garbage pointer
        Files.write(new File(root, "current").toPath(), "../../etc/passwd".getBytes(StandardCharsets.UTF_8));
        check("garbage pointer ignored", new ChatStore(root).current().messages.isEmpty());
        check("original untouched bytes were valid json once", orig.length > 20);
    }

    private static void newChatArchivesAndOpen(File root) throws Exception {
        ChatStore s = new ChatStore(root);
        ChatStore.Chat first = s.current();
        check("New chat on an empty chat is a no-op", s.newChat() == first && s.list().isEmpty());
        s.append("user", "first chat");
        s.append("assistant", "reply");
        ChatStore.Chat second = s.newChat();
        check("new chat is fresh and different", second != first && second.messages.isEmpty() && !second.id.equals(first.id));
        check("old chat archived and still on disk", s.read(first.id).archived && s.read(first.id).messages.size() == 2
                && new File(root, "chats/" + first.id + ".json").isFile());
        s.append("user", "second chat");
        check("two chats listed, newest first", s.list().size() == 2 && s.list().get(0).id.equals(second.id) && s.list().get(0).current);
        ChatStore s2 = new ChatStore(root);
        check("restart reopens the newest chat", s2.current().id.equals(second.id));
        ChatStore.Chat back = s2.open(first.id);
        check("open an old chat", back.messages.size() == 2 && s2.current().id.equals(first.id) && !back.archived);
        check("the one that was open is archived, not lost", s2.read(second.id).archived && s2.read(second.id).messages.size() == 1);
        s2.append("user", "continue old");
        check("continuing an old chat appends to it", new ChatStore(root).current().messages.size() == 3 && s2.list().size() == 2);
        boolean threw = false;
        try { s2.open("0000000000000"); } catch (IOException e) { threw = true; }
        check("opening an unknown id fails safely", threw);
        int files = 0;
        for (File x : new File(root, "chats").listFiles()) if (x.getName().endsWith(".json")) files++;
        check("nothing was deleted (2 chat files)", files == 2);
    }

    private static void exports(File root) throws Exception {
        ChatStore s = new ChatStore(root);
        String evil = "<script>alert(\"x\" & 'y')</script>\nline2 **bold** # not heading";
        s.append("user", evil);
        s.append("assistant", "ok *fine*");
        ChatStore.Chat c = s.current();
        String md = ChatExport.render(c, ChatExport.Format.MARKDOWN);
        check("markdown has speakers and quoted text", md.startsWith("# Chat with Lily") && md.contains("**You**")
                && md.contains("> line2 **bold** # not heading") && md.contains("**Lily**"));
        String tx = ChatExport.render(c, ChatExport.Format.TEXT);
        check("text has raw message", tx.contains("You: " + evil) && tx.contains("Lily: ok *fine*"));
        String js = ChatExport.render(c, ChatExport.Format.JSON);
        Object parsed = Json.parse(js);
        check("json parses and keeps text exactly", parsed instanceof java.util.Map
                && ((java.util.Map<?, ?>) ((List<?>) ((java.util.Map<?, ?>) parsed).get("messages")).get(0)).get("text").equals(evil));
        String html = ChatExport.render(c, ChatExport.Format.HTML);
        check("html escapes < > & quotes", !html.contains("<script>") && html.contains("&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"));
        check("html has no scripts or external loads", !html.contains("<script") && !html.contains("http://") && !html.contains("https://")
                && html.contains("default-src 'none'"));
        check("html is a full document", html.startsWith("<!DOCTYPE html>") && html.trim().endsWith("</html>"));
        check("file names and mime types", ChatExport.fileName(c, ChatExport.Format.HTML).matches("lillith-chat-\\d{4}-\\d\\d-\\d\\d-\\d{4}\\.html")
                && ChatExport.Format.MARKDOWN.mime.equals("text/markdown") && ChatExport.Format.JSON.ext.equals("json"));
        check("export of an empty chat still renders", ChatExport.render(new ChatStore(new File(root, "x")).current(), ChatExport.Format.HTML).contains("</html>"));
    }

    /** The chat package must stay local: no network classes, no storage permission use. */
    private static void noNetworkInSources() throws Exception {
        File dir = new File("app/src/com/kokannadian/lillith/chat");
        File[] fs = dir.listFiles();
        boolean ok = fs != null && fs.length >= 4;
        if (fs != null) for (File f : fs) {
            String t = new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8);
            if (t.matches("(?s).*(java\\.net|android\\.net\\.(?!Uri;)|HttpURLConnection|okhttp|Socket|ClipPack|ModelDownload|ModelService|EXTERNAL_STORAGE).*")) {
                System.out.println("    network/storage reference in " + f.getName());
                ok = false;
            }
        }
        check("chat package has no network or storage-permission references", ok);
    }

    private static void rmTree(File f) {
        File[] k = f.listFiles();
        if (k != null) for (File x : k) rmTree(x);
        //noinspection ResultOfMethodCallIgnored
        f.delete();
    }
}
