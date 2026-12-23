import sys,shutil
root=sys.argv[1]
L=root+'/crates/lillith-learn/src/'
shutil.copy('/workspace/lillith/mem-item4/share.rs',L+'share.rs')
shutil.copy('/workspace/lillith/mem-item4/share_tests.rs',L+'share_tests.rs')
def ed(p,o,n):
    s=open(p).read(); assert s.count(o)==1,(p,o); open(p,'w').write(s.replace(o,n))
ed(L+'lib.rs','pub mod scheduler;\n','pub mod scheduler;\npub mod share;\n')
ed(L+'store.rs','''            Some(w) => format!(
                "url: {}\\nfetched_via: tor\\ntrip_id: {}\\n",
                q(&w.url),
                q(&w.trip_id)
            ),''','''            // A page Ko shared arrived over the local share socket; every
            // other web note came over Tor on a trip.
            Some(w) => format!(
                "url: {}\\nfetched_via: {}\\ntrip_id: {}\\n",
                q(&w.url),
                if self.source_type == "shared" {
                    "share"
                } else {
                    "tor"
                },
                q(&w.trip_id)
            ),''')
W=root+'/apps/lillith/src/learn_wiring.rs'
ed(W,'''/// A sender that forwards everything to `feed` and shows each event to the''','''/// Starts the "Share this page with Lillith" socket when
/// `[learn] share_socket = true` (off by default) and learning + memory are
/// on. Keep the handle alive; dropping it removes the socket.
pub fn start_share(cfg: &Config) -> Option<lillith_learn::share::ShareServer> {
    let s = lillith_learn::share::ShareServer::spawn(cfg);
    tracing::info!(
        on = s.is_some(),
        share_socket = cfg.learn.share_socket,
        "share socket"
    );
    s
}

/// A sender that forwards everything to `feed` and shows each event to the''')
M=root+'/apps/lillith/src/main.rs'
ed(M,'''    let learner = learn_wiring::start(&cfg, !cli.no_llm);
''','''    let learner = learn_wiring::start(&cfg, !cli.no_llm);
    let _share = learn_wiring::start_share(&cfg);
''')
D=root+'/docs/SELF_LEARNING.md'
ed(D,'''- Audit: `<ts>\\tLEARN\\tshare\\t<host>\\tnote=<id>` (no page text).
''','''- Audit: `<ts>\\tLEARN\\tshare\\t<host>\\tnote=<id>` (no page text).

**Built (P6 socket, 2026-11-15):** `crates/lillith-learn/src/share.rs`,
started from `apps/lillith/src/learn_wiring.rs` (`start_share`) only with
`[learn] share_socket = true` (off by default) and learning + memory on.
Linux/Unix only: `<runtime dir>/share.sock` (dir 0700, socket 0600, peer
uid must equal ours via `SO_PEERCRED` / `getpeereid`, else refused); one
JSON line `{"url","title","text"}` ≤ 512 KiB in, `ok <note id>` or
`refused: <why>` out. Only `http(s)://` URLs, tracking parameters
stripped; `block_hosts` (and their subdomains) plus a built-in denylist
(bank / payment / password-manager hosts, webmail, `accounts.` / `login.`
/ `auth.` hosts, login / auth / password / checkout / payment / compose
paths) are refused with a `share-refused` audit line. Lines the ingest
filter or the worker action filter reject (role / instruction text,
persona or safeword words, "pipe to sh" lines) are cut; a page with the
safeword or nothing left is refused whole. The page is stored straight
away as a `web` note (`source.type = shared`, `url:` set,
`fetched_via: share`, confidence 0.4, no model call), under the
knowledge lock. Nothing is fetched and no browser file is opened. Not
built yet: the browser extension + native-messaging host, the KDE share
action, a Windows transport, and the Knowledge panel's "recent shared
pages" list.
''')
print("item4 applied")
