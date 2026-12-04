package com.kokannadian.lillith;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;

/**
 * Renders the chat into the prompt text the model was trained on (plain Java,
 * unit-tested on the host). The style follows the GGUF's own embedded
 * template: Dolphin 3.0 (both download choices) is ChatML; a stock Llama 3
 * Instruct GGUF gets the Llama 3 header format. BOS is not written here: the
 * tokenizer adds it (llama_tokenize add_special).
 */
final class ChatTemplate {
    enum Style { CHATML, LLAMA3 }

    private ChatTemplate() {}

    /** The style for a GGUF's tokenizer.chat_template (null/unknown: ChatML, Dolphin's format). */
    static Style detect(String embedded) {
        if (embedded == null) return Style.CHATML;
        if (embedded.contains("<|im_start|>")) return Style.CHATML;
        if (embedded.contains("<|start_header_id|>")) return Style.LLAMA3;
        return Style.CHATML;
    }

    /** One turn; roles are system / user / assistant. Unknown roles become user. */
    static String turn(Style s, String role, String content) {
        String r = role == null ? "user" : role.toLowerCase(Locale.ROOT);
        if (!r.equals("system") && !r.equals("assistant")) r = "user";
        String c = content == null ? "" : content;
        if (s == Style.LLAMA3) {
            return "<|start_header_id|>" + r + "<|end_header_id|>\n\n" + c.trim() + "<|eot_id|>";
        }
        return "<|im_start|>" + r + "\n" + c + "<|im_end|>\n";
    }

    /** Header the reply follows. */
    static String assistantHeader(Style s) {
        return s == Style.LLAMA3 ? "<|start_header_id|>assistant<|end_header_id|>\n\n" : "<|im_start|>assistant\n";
    }

    /** The whole chat (role/content pairs, system first), ready for the reply. */
    static String render(Style s, List<String[]> turns) {
        StringBuilder b = new StringBuilder();
        for (String[] t : turns) b.append(turn(s, t[0], t[1]));
        return b.append(assistantHeader(s)).toString();
    }

    /** Only the leading system turn (kept whole when the chat is cut to fit), or null. */
    static String systemPrefix(Style s, List<String[]> turns) {
        if (turns.isEmpty() || !"system".equals(turns.get(0)[0])) return null;
        return turn(s, "system", turns.get(0)[1]);
    }

    /**
     * Token pieces arrive as raw bytes and a multi-byte character (emoji,
     * accents) can be split across two tokens: this keeps the unfinished tail
     * until the rest arrives, so the streamed text never shows broken glyphs.
     */
    static final class Utf8Stream {
        private final ByteArrayOutputStream pending = new ByteArrayOutputStream();

        /** Adds a piece; returns the text that is now complete (maybe ""). */
        String add(byte[] piece) {
            pending.write(piece, 0, piece.length);
            byte[] all = pending.toByteArray();
            int end = completeLength(all);
            pending.reset();
            pending.write(all, end, all.length - end);
            return new String(all, 0, end, StandardCharsets.UTF_8);
        }

        /** Whatever is left (an incomplete character decodes as U+FFFD). */
        String flush() {
            String s = new String(pending.toByteArray(), StandardCharsets.UTF_8);
            pending.reset();
            return s;
        }

        /** Length of {@code b} without a trailing, unfinished UTF-8 sequence. */
        static int completeLength(byte[] b) {
            int n = b.length;
            for (int back = 1; back <= 3 && back <= n; back++) {
                int c = b[n - back] & 0xff;
                if ((c & 0xC0) == 0x80) continue; // continuation byte: keep looking for the lead
                int need = c >= 0xF0 ? 4 : c >= 0xE0 ? 3 : c >= 0xC0 ? 2 : 1;
                return need > back ? n - back : n;
            }
            return n;
        }
    }
}
