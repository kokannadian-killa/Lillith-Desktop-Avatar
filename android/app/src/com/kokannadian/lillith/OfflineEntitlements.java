package com.kokannadian.lillith;

import java.util.HashMap;
import java.util.Map;

/**
 * Android mirror of the desktop offline entitlements (crates/lillith-core/src/entitlements.rs and
 * the [offline] config defaults). Pure logic, no Android classes, no network.
 *
 * <p>Identity ({@link Identity}) is separate from entitlements. Tiers are informational for the
 * local user: nothing in the app asks them before doing what it does today.
 *
 * <p>Cache rules (same as desktop): fresh for one TTL (default 24 h); past that, while local-only
 * mode is on or offline is simulated, one more TTL of offline grace keeps the cached tier; after
 * that, or when the cache is missing, corrupt, future-dated (beyond 5 min clock skew) or has a zero
 * TTL, the local default tier (Ultra) is used.
 */
final class OfflineEntitlements {
    static final long DEFAULT_TTL_SECS = 86_400L;
    static final long CLOCK_SKEW_SECS = 300L;
    static final String DEFAULT_ENDPOINT = "http://127.0.0.1:8080";
    static final String LOCAL_DEFAULT_TIER = "ultra";

    static final String SRC_CACHE = "cache";
    static final String SRC_GRACE = "offline grace";
    static final String SRC_DEFAULT = "local default";
    static final String SRC_DEV = "dev override";

    private OfflineEntitlements() {}

    /** Who the user is. Separate from what tier they have. */
    static final class Identity {
        final String id;
        final String displayName;
        final boolean mock;

        Identity(String id, String displayName, boolean mock) {
            this.id = id;
            this.displayName = displayName;
            this.mock = mock;
        }
    }

    /** Local identity; the mock one only exists when the dev drawer is built in and switched on. */
    static Identity identity(boolean devDrawerBuilt, boolean mockAuth) {
        if (devDrawerBuilt && mockAuth) return new Identity("mock:test-user", "Test User (mock)", true);
        return new Identity("local:android", "Local user", false);
    }

    /** A cached tier. */
    static final class Snapshot {
        final String tier;
        final long cachedAt;
        final long ttl;

        Snapshot(String tier, long cachedAt, long ttl) {
            this.tier = tier;
            this.cachedAt = cachedAt;
            this.ttl = ttl;
        }

        boolean sane(long now) {
            return validTier(tier) && ttl >= 1 && cachedAt >= 0 && cachedAt <= now + CLOCK_SKEW_SECS;
        }

        boolean fresh(long now) {
            return now < cachedAt + ttl;
        }

        boolean inGrace(long now) {
            return !fresh(now) && now < cachedAt + ttl * 2;
        }
    }

    static final class Read {
        final String tier;
        final String source;

        Read(String tier, String source) {
            this.tier = tier;
            this.source = source;
        }
    }

    static boolean validTier(String t) {
        return "free".equals(t) || "pro".equals(t) || "ultra".equals(t);
    }

    /** Cache file text: three "key=value" lines. Null when missing, corrupt or implausible. */
    static Snapshot parseCache(String text, long now) {
        if (text == null || text.length() > 64 * 1024) return null;
        Map<String, String> kv = new HashMap<>();
        for (String line : text.split("\n")) {
            String l = line.trim();
            if (l.isEmpty() || l.startsWith("#")) continue;
            int eq = l.indexOf('=');
            if (eq <= 0) return null;
            kv.put(l.substring(0, eq).trim(), l.substring(eq + 1).trim());
        }
        try {
            String tier = kv.get("tier");
            String at = kv.get("cached_at");
            String ttl = kv.get("ttl_secs");
            if (tier == null || at == null || ttl == null) return null;
            Snapshot s = new Snapshot(tier.toLowerCase(java.util.Locale.ROOT), Long.parseLong(at), Long.parseLong(ttl));
            return s.sane(now) ? s : null;
        } catch (NumberFormatException e) {
            return null;
        }
    }

    static String formatCache(Snapshot s) {
        return "tier=" + s.tier + "\ncached_at=" + s.cachedAt + "\nttl_secs=" + s.ttl + "\n";
    }

    /**
     * The tier in effect. {@code offline} = local-only mode or simulated offline (grace applies).
     * {@code devOverride} is honoured only when the dev drawer is built in.
     */
    static Read decide(Snapshot cached, boolean offline, long now, boolean devDrawerBuilt, String devOverride) {
        if (devDrawerBuilt && devOverride != null && validTier(devOverride.trim().toLowerCase(java.util.Locale.ROOT))) {
            return new Read(devOverride.trim().toLowerCase(java.util.Locale.ROOT), SRC_DEV);
        }
        if (cached != null && cached.sane(now)) {
            Snapshot s = cached.ttl > DEFAULT_TTL_SECS ? new Snapshot(cached.tier, cached.cachedAt, DEFAULT_TTL_SECS) : cached;
            if (s.fresh(now)) return new Read(s.tier, SRC_CACHE);
            if (offline && s.inGrace(now)) return new Read(s.tier, SRC_GRACE);
        }
        return new Read(LOCAL_DEFAULT_TIER, SRC_DEFAULT);
    }

    /** Loopback only: http(s)://127.x.x.x, localhost or [::1], optional valid port, no user info. */
    static boolean isLoopbackEndpoint(String url) {
        if (url == null) return false;
        String lower = url.trim().toLowerCase(java.util.Locale.ROOT);
        String rest;
        if (lower.startsWith("http://")) rest = lower.substring(7);
        else if (lower.startsWith("https://")) rest = lower.substring(8);
        else return false;
        int cut = rest.length();
        for (char c : new char[] {'/', '?', '#'}) {
            int i = rest.indexOf(c);
            if (i >= 0 && i < cut) cut = i;
        }
        String authority = rest.substring(0, cut);
        if (authority.isEmpty() || authority.indexOf('@') >= 0) return false;
        String host;
        String port = null;
        if (authority.startsWith("[")) {
            int end = authority.indexOf(']');
            if (end < 0) return false;
            host = "[" + authority.substring(1, end) + "]";
            String tail = authority.substring(end + 1);
            if (tail.startsWith(":")) port = tail.substring(1);
            else if (!tail.isEmpty()) return false;
        } else {
            int colon = authority.indexOf(':');
            if (colon >= 0) {
                host = authority.substring(0, colon);
                port = authority.substring(colon + 1);
                if (port.indexOf(':') >= 0) return false;
            } else {
                host = authority;
            }
        }
        if (port != null) {
            if (port.isEmpty() || port.length() > 5) return false;
            for (int i = 0; i < port.length(); i++) if (!Character.isDigit(port.charAt(i))) return false;
            if (Integer.parseInt(port) > 65535) return false;
        }
        if (host.equals("localhost") || host.equals("[::1]")) return true;
        String[] p = host.split("\\.", -1);
        if (p.length != 4 || !p[0].equals("127")) return false;
        for (String o : p) {
            if (o.isEmpty() || o.length() > 3) return false;
            for (int i = 0; i < o.length(); i++) if (!Character.isDigit(o.charAt(i))) return false;
            if (Integer.parseInt(o) > 255) return false;
        }
        return true;
    }

    /** The endpoint to use: the saved one if loopback, else the default. */
    static String effectiveEndpoint(String saved) {
        return isLoopbackEndpoint(saved) ? saved.trim() : DEFAULT_ENDPOINT;
    }
}
