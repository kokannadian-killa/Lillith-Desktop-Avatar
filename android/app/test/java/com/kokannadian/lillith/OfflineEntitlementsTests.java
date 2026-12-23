package com.kokannadian.lillith;

/** JVM tests for the Android offline entitlements mirror. Run with android/offline-tests.sh. */
public final class OfflineEntitlementsTests {
    private static int fails = 0, checks = 0;

    static void eq(String what, Object want, Object got) {
        checks++;
        if (want == null ? got != null : !want.equals(got)) {
            fails++;
            System.out.println("FAIL " + what + ": want " + want + " got " + got);
        } else {
            System.out.println("  ok   " + what);
        }
    }

    static OfflineEntitlements.Snapshot snap(String tier, long at, long ttl) {
        return new OfflineEntitlements.Snapshot(tier, at, ttl);
    }

    public static void main(String[] a) {
        final long D = 86_400L;
        final long T0 = 1_800_000_000L;

        OfflineEntitlements.Read r = OfflineEntitlements.decide(snap("pro", T0, D), true, T0 + 10, false, null);
        eq("fresh cache used", "pro/" + OfflineEntitlements.SRC_CACHE, r.tier + "/" + r.source);
        r = OfflineEntitlements.decide(snap("pro", T0, D), true, T0 + D - 1, false, null);
        eq("fresh until the TTL ends", "pro", r.tier);
        r = OfflineEntitlements.decide(snap("pro", T0, D), true, T0 + D + 10, false, null);
        eq("expired + offline: grace keeps cached tier", "pro/" + OfflineEntitlements.SRC_GRACE, r.tier + "/" + r.source);
        r = OfflineEntitlements.decide(snap("pro", T0, D), true, T0 + 2 * D - 1, false, null);
        eq("grace lasts one more TTL", OfflineEntitlements.SRC_GRACE, r.source);
        r = OfflineEntitlements.decide(snap("pro", T0, D), true, T0 + 2 * D + 1, false, null);
        eq("after grace: local default ultra", "ultra/" + OfflineEntitlements.SRC_DEFAULT, r.tier + "/" + r.source);
        r = OfflineEntitlements.decide(snap("pro", T0, D), false, T0 + D + 10, false, null);
        eq("expired and not offline: local default", OfflineEntitlements.SRC_DEFAULT, r.source);
        r = OfflineEntitlements.decide(null, true, T0, false, null);
        eq("no cache: local default ultra", "ultra/" + OfflineEntitlements.SRC_DEFAULT, r.tier + "/" + r.source);
        r = OfflineEntitlements.decide(snap("pro", T0, 10 * D), true, T0 + 2 * D, false, null);
        eq("cache TTL is capped at 24 h", OfflineEntitlements.SRC_DEFAULT, r.source);

        eq("good cache parses", "pro", OfflineEntitlements.parseCache("tier=pro\ncached_at=" + T0 + "\nttl_secs=86400\n", T0 + 5).tier);
        eq("garbage is rejected", null, OfflineEntitlements.parseCache("nonsense", T0));
        eq("missing field is rejected", null, OfflineEntitlements.parseCache("tier=pro\ncached_at=" + T0 + "\n", T0));
        eq("bad number is rejected", null, OfflineEntitlements.parseCache("tier=pro\ncached_at=abc\nttl_secs=5\n", T0));
        eq("unknown tier is rejected", null, OfflineEntitlements.parseCache("tier=gold\ncached_at=" + T0 + "\nttl_secs=5\n", T0));
        eq("zero TTL is rejected", null, OfflineEntitlements.parseCache("tier=pro\ncached_at=" + T0 + "\nttl_secs=0\n", T0));
        eq("future-dated is rejected", null, OfflineEntitlements.parseCache("tier=pro\ncached_at=" + (T0 + 3600) + "\nttl_secs=5\n", T0));
        eq("small clock skew accepted", true, OfflineEntitlements.parseCache("tier=pro\ncached_at=" + (T0 + 200) + "\nttl_secs=5\n", T0) != null);
        eq("null text rejected", null, OfflineEntitlements.parseCache(null, T0));
        eq("round trip", "free", OfflineEntitlements.parseCache(OfflineEntitlements.formatCache(snap("free", T0, D)), T0).tier);
        r = OfflineEntitlements.decide(OfflineEntitlements.parseCache("tier=pro\ncached_at=" + T0 + "\nttl_secs=0\n", T0), true, T0, false, null);
        eq("zero-TTL cache falls back to ultra", "ultra", r.tier);

        r = OfflineEntitlements.decide(null, true, T0, false, "free");
        eq("override ignored when drawer not built", "ultra/" + OfflineEntitlements.SRC_DEFAULT, r.tier + "/" + r.source);
        r = OfflineEntitlements.decide(null, true, T0, true, "free");
        eq("override honoured in dev build", "free/" + OfflineEntitlements.SRC_DEV, r.tier + "/" + r.source);
        r = OfflineEntitlements.decide(null, true, T0, true, "real");
        eq("'real' override means no override", OfflineEntitlements.SRC_DEFAULT, r.source);
        eq("shipped build flag is off", false, DevFlags.DEV_DRAWER);

        eq("local identity", "local:android", OfflineEntitlements.identity(false, true).id);
        eq("mock identity only in dev build", "mock:test-user", OfflineEntitlements.identity(true, true).id);
        eq("dev build without mock: local", "local:android", OfflineEntitlements.identity(true, false).id);

        for (String ok : new String[] {"http://127.0.0.1:8080", "http://localhost:8080", "https://127.0.0.1", "http://[::1]:8080/v1", "http://127.5.5.5:1", "HTTP://LOCALHOST"})
            eq("loopback ok: " + ok, true, OfflineEntitlements.isLoopbackEndpoint(ok));
        for (String bad : new String[] {null, "", "http://example.com", "http://192.168.1.2:8080", "http://127.0.0.1.evil.com", "http://evil@127.0.0.1", "ftp://127.0.0.1", "127.0.0.1:8080", "http://0.0.0.0:8080", "http://10.0.2.2:8080", "http://127.0.0.1:99999", "http://127.0.0.1:abc", "http://[::2]", "http://127.0.0.300"})
            eq("loopback rejected: " + bad, false, OfflineEntitlements.isLoopbackEndpoint(bad));
        eq("non-loopback saved endpoint falls back to default", OfflineEntitlements.DEFAULT_ENDPOINT, OfflineEntitlements.effectiveEndpoint("http://example.com"));
        eq("loopback saved endpoint kept", "http://localhost:9090", OfflineEntitlements.effectiveEndpoint("http://localhost:9090"));

        System.out.println("OfflineEntitlementsTests: " + checks + " checks, " + fails + " failed");
        if (fails > 0) System.exit(1);
        System.out.println("OfflineEntitlementsTests: all passed");
    }
}
