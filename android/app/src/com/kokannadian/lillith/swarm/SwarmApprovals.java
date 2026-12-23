package com.kokannadian.lillith.swarm;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Approval cards for file creates, overwrites and deletes. Each card is bound to the exact action,
 * path, new content and the file's content before the change (SHA-256), carries a fresh random
 * nonce, and is single use. A card not answered in time, or answered after the screen was left,
 * counts as no. Nothing here is ever saved into a template.
 */
final class SwarmApprovals {
    enum Answer { APPROVED, DENIED, TIMEOUT, STOPPED, UNKNOWN }

    static final class Card {
        final String id;
        final String nonce;
        final String kind; // "create", "overwrite" or "delete"
        final String path; // relative to the project folder
        final String content; // new content (null for delete)
        final String before; // content before (null if the file did not exist)
        final String binding;
        final long expiresAt;
        boolean used;

        Card(String id, String nonce, String kind, String path, String content, String before, long expiresAt) {
            this.id = id;
            this.nonce = nonce;
            this.kind = kind;
            this.path = path;
            this.content = content;
            this.before = before;
            this.expiresAt = expiresAt;
            this.binding = bind(nonce, kind, path, content, before);
        }
    }

    private final Map<String, Card> cards = new LinkedHashMap<>();
    private final SecureRandom rnd = new SecureRandom();
    private final long timeoutMs;
    private int seq;

    SwarmApprovals(long timeoutMs) {
        this.timeoutMs = timeoutMs;
    }

    long timeoutMs() {
        return timeoutMs;
    }

    static String sha256(String s) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            byte[] b = md.digest((s == null ? "\u0000none" : s).getBytes(StandardCharsets.UTF_8));
            StringBuilder sb = new StringBuilder();
            for (byte x : b) sb.append(String.format("%02x", x));
            return sb.toString();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }

    static String bind(String nonce, String kind, String path, String content, String before) {
        return sha256(nonce + "\u0000" + kind + "\u0000" + path + "\u0000" + sha256(content) + "\u0000" + sha256(before));
    }

    private static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02x", x));
        return sb.toString();
    }

    synchronized Card open(String kind, String path, String content, String before, long now) {
        byte[] n = new byte[16];
        rnd.nextBytes(n);
        Card c = new Card("a" + (++seq) + "-" + hex(n).substring(0, 8), hex(n), kind, path, content, before, now + timeoutMs);
        cards.put(c.id, c);
        return c;
    }

    synchronized Card get(String id) {
        return cards.get(id);
    }

    /** The one pending card, if any (the swarm asks one at a time). */
    synchronized Card pending() {
        for (Card c : cards.values()) if (!c.used) return c;
        return null;
    }

    /**
     * Answers a card. The answer must carry the card's id and the binding shown on it; a wrong
     * binding, an unknown id or a second answer runs nothing.
     */
    synchronized Answer answer(String id, String binding, boolean yes, long now) {
        Card c = cards.get(id);
        if (c == null || c.used) return Answer.UNKNOWN;
        if (binding == null || !MessageDigest.isEqual(binding.getBytes(StandardCharsets.UTF_8),
                c.binding.getBytes(StandardCharsets.UTF_8))) {
            return Answer.UNKNOWN;
        }
        c.used = true;
        cards.remove(id);
        if (now > c.expiresAt) return Answer.TIMEOUT;
        return yes ? Answer.APPROVED : Answer.DENIED;
    }

    /** Marks the card used without approval (timeout, stop, screen left). */
    synchronized Answer close(String id, Answer why) {
        Card c = cards.remove(id);
        if (c == null || c.used) return Answer.UNKNOWN;
        c.used = true;
        return why;
    }

    synchronized void closeAll() {
        for (Card c : cards.values()) c.used = true;
        cards.clear();
    }
}
