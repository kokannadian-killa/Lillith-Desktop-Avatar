package com.kokannadian.lillith.chat;

import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;

/** Renders one conversation as Markdown, plain text, JSON or HTML. Pure Java. */
public final class ChatExport {
    private ChatExport() {}

    /** Export formats: label shown to Ko, file extension, MIME type for the file dialog. */
    public enum Format {
        MARKDOWN("Markdown (.md)", "md", "text/markdown"),
        TEXT("Plain text (.txt)", "txt", "text/plain"),
        JSON("JSON (.json)", "json", "application/json"),
        HTML("HTML (.html)", "html", "text/html");

        public final String label, ext, mime;

        Format(String label, String ext, String mime) {
            this.label = label;
            this.ext = ext;
            this.mime = mime;
        }
    }

    public static String render(ChatStore.Chat c, Format f) {
        switch (f) {
            case MARKDOWN: return markdown(c);
            case TEXT: return text(c);
            case JSON: return json(c);
            default: return html(c);
        }
    }

    /** Suggested file name for the file dialog, e.g. "lillith-chat-2026-12-06-1010.md". */
    public static String fileName(ChatStore.Chat c, Format f) {
        return "lillith-chat-" + fmt(c.created, "yyyy-MM-dd-HHmm") + "." + f.ext;
    }

    static String who(String role) {
        return "user".equals(role) ? "You" : "Lily";
    }

    private static String fmt(long t, String pattern) {
        SimpleDateFormat s = new SimpleDateFormat(pattern, Locale.US);
        s.setTimeZone(TimeZone.getDefault());
        return s.format(new Date(t));
    }

    private static String markdown(ChatStore.Chat c) {
        StringBuilder sb = new StringBuilder();
        sb.append("# Chat with Lily\n\n_Started ").append(fmt(c.created, "yyyy-MM-dd HH:mm")).append("_\n");
        for (ChatStore.Message m : c.messages) {
            sb.append("\n**").append(who(m.role)).append("** (").append(fmt(m.time, "yyyy-MM-dd HH:mm")).append("):\n\n");
            // Message text is stored as-is; a blockquote keeps it from turning into headings or lists.
            for (String line : m.text.split("\n", -1)) sb.append("> ").append(line).append('\n');
        }
        return sb.toString();
    }

    private static String text(ChatStore.Chat c) {
        StringBuilder sb = new StringBuilder("Chat with Lily, started ").append(fmt(c.created, "yyyy-MM-dd HH:mm")).append("\n");
        for (ChatStore.Message m : c.messages) {
            sb.append("\n[").append(fmt(m.time, "yyyy-MM-dd HH:mm")).append("] ").append(who(m.role)).append(": ")
                    .append(m.text).append('\n');
        }
        return sb.toString();
    }

    private static String json(ChatStore.Chat c) {
        Map<String, Object> o = new LinkedHashMap<>();
        o.put("app", "Lillith");
        o.put("id", c.id);
        o.put("created", c.created);
        o.put("updated", c.updated);
        List<Object> ms = new ArrayList<>();
        for (ChatStore.Message m : c.messages) {
            Map<String, Object> mo = new LinkedHashMap<>();
            mo.put("role", m.role);
            mo.put("text", m.text);
            mo.put("time", m.time);
            ms.add(mo);
        }
        o.put("messages", ms);
        return Json.write(o, true);
    }

    /** Escapes text for HTML element content and attribute values. */
    public static String esc(String s) {
        StringBuilder sb = new StringBuilder(s.length() + 16);
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            switch (ch) {
                case '&': sb.append("&amp;"); break;
                case '<': sb.append("&lt;"); break;
                case '>': sb.append("&gt;"); break;
                case '"': sb.append("&quot;"); break;
                case '\'': sb.append("&#39;"); break;
                default: sb.append(ch);
            }
        }
        return sb.toString();
    }

    private static String html(ChatStore.Chat c) {
        StringBuilder sb = new StringBuilder();
        sb.append("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n")
          .append("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n")
          .append("<title>Chat with Lily</title>\n<style>body{font-family:sans-serif;max-width:48em;margin:1em auto;padding:0 1em}")
          .append(".m{margin:.8em 0;padding:.5em .8em;border-radius:.5em;background:#eee;white-space:pre-wrap}")
          .append(".user{background:#dde8ff}.t{color:#666;font-size:.8em}</style></head><body>\n")
          .append("<h1>Chat with Lily</h1>\n<p class=\"t\">Started ").append(esc(fmt(c.created, "yyyy-MM-dd HH:mm"))).append("</p>\n");
        for (ChatStore.Message m : c.messages) {
            sb.append("<div class=\"m ").append("user".equals(m.role) ? "user" : "lily").append("\"><b>")
              .append(who(m.role)).append("</b> <span class=\"t\">").append(esc(fmt(m.time, "yyyy-MM-dd HH:mm")))
              .append("</span><br>").append(esc(m.text)).append("</div>\n");
        }
        return sb.append("</body></html>\n").toString();
    }
}
