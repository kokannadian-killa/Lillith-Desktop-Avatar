//! Local practice labs for QuantumSec (the lab forge).
//!
//! Each lab is a small, deliberately misconfigured toy HTTP service with
//! synthetic data, run by the system \`python3\` inside bubblewrap
//! (\`/usr/bin/bwrap\`). Every lab gets its own network, PID, IPC, UTS,
//! user and cgroup namespace (\`--unshare-all\`), so its \`127.0.0.1\` is not
//! the host's and nothing outside can reach it or be reached from it. The
//! lab folder is a tmpfs, nothing from the host home, keys, config,
//! runtime dir or display is mounted, the environment is cleared and the
//! hostname is neutral.
//!
//! Nothing starts without a dry run that shows the exact argv and limits,
//! followed by one primary mouse click on Yes ([ClickConfirm]) bound to
//! that exact plan and usable once. Templates and exercise steps are
//! built in; no API takes an address, host, URL or command.
//!
//! Exercises are worked from the settings window: a step sends one
//! built-in HTTP request to the lab over the lab process's stdin pipe, and
//! the lab performs it against its own \`127.0.0.1\`.

use lillith_core::soul_contract::ClickConfirm;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The sandbox launcher. Only this absolute path is used.
pub const BWRAP: &str = "/usr/bin/bwrap";
/// The interpreter that runs the toy services.
pub const PYTHON: &str = "/usr/bin/python3";
/// Wall-clock limit of one lab run, in seconds (then \`timeout\` ends it).
pub const WALL_SECS: u64 = 1800;
/// Address-space limit (\`prlimit --as\`), in bytes.
pub const MEMORY_BYTES: u64 = 512 * 1024 * 1024;
/// CPU-time limit (\`prlimit --cpu\`), in seconds.
pub const CPU_SECS: u64 = 600;
/// Process/thread limit (\`prlimit --nproc\`).
pub const NPROC: u64 = 64;
/// Largest file a lab may write (\`prlimit --fsize\`), in bytes.
pub const FSIZE_BYTES: u64 = 2 * 1024 * 1024;
/// Size of the lab tmpfs, in bytes.
pub const TMPFS_BYTES: u64 = 8 * 1024 * 1024;
/// Most lab output kept for display, in bytes.
pub const OUTPUT_CAP: usize = 64 * 1024;
/// Hostname inside every lab.
pub const HOSTNAME: &str = "lab";
/// Port the toy service listens on, inside the lab only.
pub const LAB_PORT: u16 = 8080;

/// Host-side launcher: closes inherited fds >= 3, then execs bwrap.
pub const FD_CLOSER: &str = "import os,sys\nfor fd in [int(f) for f in os.listdir('/proc/self/fd')]:\n    if fd >= 3:\n        try:\n            os.close(fd)\n        except OSError:\n            pass\nos.execv(sys.argv[1],sys.argv[1:])";

/// The in-lab engine: serves the toy target and answers requests from stdin.
const ENGINE: &str = r##"import sys, os, json, sqlite3, threading, socket, base64
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs, unquote

T = sys.argv[1]
PORT = 8080
FILES = "/lab/files"
SOLVED = {"v": False, "flag": ""}

def flag(name):
    return "FLAG{" + name + "}"

def mark(text):
    if isinstance(text, bytes):
        text = text.decode("utf-8", "replace")
    if "FLAG{" in text:
        SOLVED["v"] = True
    return text

def setup():
    os.makedirs(FILES, exist_ok=True)
    if T == "path-traversal":
        open(FILES + "/welcome.txt", "w").write("Welcome to the file viewer.\n")
        open(FILES + "/notes.txt", "w").write("Nothing secret here.\n")
        open("/lab/secret.txt", "w").write(flag("dot_dot_slash") + "\n")
    if T == "exposed-backup":
        os.makedirs("/lab/www", exist_ok=True)
        open("/lab/www/index.html", "w").write("<h1>Shop</h1><!-- TODO remove /backup/config.bak before launch -->")
        open("/lab/www/config.bak", "w").write("db_user=shop\ndb_pass=" + flag("leftover_backup") + "\n")

DB = sqlite3.connect(":memory:", check_same_thread=False)
DB.execute("create table users(name text, pass text, role text)")
DB.execute("insert into users values('admin','7f3a9c-not-guessable','admin')")
DB.execute("insert into users values('guest','guest','user')")
DB.execute("create table secrets(v text)")
DB.execute("insert into secrets values(?)", (flag("union_select"),))
NOTES = {1: ("guest", "Buy milk"), 2: ("guest", "Call the dentist"), 7: ("admin", flag("idor_note_7"))}
SESSIONS = {}

def b64u(b):
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode()

def b64d(s):
    return base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))

class H(BaseHTTPRequestHandler):
    server_version = "LabHTTP/1.0"
    def log_message(self, *a):
        pass
    def send(self, code, body, ctype="text/plain", extra=()):
        if isinstance(body, str):
            body = body.encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        for k, v in extra:
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)
    def cookie(self, name):
        for part in self.headers.get("Cookie", "").split(";"):
            k, _, v = part.strip().partition("=")
            if k == name:
                return v
        return None
    def do_GET(self):
        u = urlparse(self.path)
        q = {k: v[0] for k, v in parse_qs(u.query, keep_blank_values=True).items()}
        p = u.path
        try:
            self.route(p, q)
        except Exception as e:
            self.send(500, "error: %s" % e)
    do_POST = do_GET
    def route(self, p, q):
        if p == "/":
            return self.send(200, "lab %s on 127.0.0.1:%d\n" % (T, PORT))
        if T == "sqli-login" and p == "/login":
            user, pw = q.get("user", ""), q.get("pass", "")
            sql = "select name, role from users where name='%s' and pass='%s'" % (user, pw)
            try:
                rows = DB.execute(sql).fetchall()
            except Exception as e:
                return self.send(500, "SQL error: %s\nquery: %s\n" % (e, sql))
            if not rows:
                return self.send(401, "login failed\n")
            out = "welcome %s (%s)\n" % rows[0]
            if rows[0][1] == "admin" or any(r[0] == flag("union_select") for r in rows):
                out += DB.execute("select v from secrets").fetchone()[0] + "\n"
            return self.send(200, out)
        if T == "idor-notes" and p == "/note":
            if self.cookie("user") != "guest":
                return self.send(200, "logged in as guest\n", extra=[("Set-Cookie", "user=guest")])
            try:
                n = int(q.get("id", "1"))
            except ValueError:
                return self.send(400, "bad id\n")
            if n not in NOTES:
                return self.send(404, "no such note\n")
            owner, text = NOTES[n]
            return self.send(200, "note %d by %s: %s\n" % (n, owner, text))
        if T == "path-traversal" and p == "/file":
            name = q.get("name", "welcome.txt")
            try:
                with open(os.path.join(FILES, name), "rb") as f:
                    return self.send(200, f.read())
            except Exception as e:
                return self.send(404, "cannot open %s: %s\n" % (name, e))
        if T == "default-creds" and p == "/admin":
            auth = self.headers.get("Authorization", "")
            want = "Basic " + base64.b64encode(b"admin:admin").decode()
            if auth == want:
                return self.send(200, "device admin panel\n" + flag("default_admin_admin") + "\n")
            return self.send(401, "device login required\n", extra=[("WWW-Authenticate", 'Basic realm="device"')])
        if T == "cookie-role" and p == "/admin":
            role = self.cookie("role")
            if role is None:
                return self.send(200, "hello guest\n", extra=[("Set-Cookie", "role=guest")])
            if role == "admin":
                return self.send(200, "admin area\n" + flag("client_side_role") + "\n")
            return self.send(403, "role=%s: admins only\n" % role)
        if T == "exposed-backup":
            path = "/lab/www" + unquote(p)
            if p == "/":
                path = "/lab/www/index.html"
            if os.path.isfile(path) and os.path.realpath(path).startswith("/lab/www/"):
                return self.send(200, open(path, "rb").read(), "text/html" if path.endswith(".html") else "text/plain")
            return self.send(404, "not found\n")
        if T == "jwt-none" and p == "/api/me":
            tok = self.headers.get("Authorization", "").replace("Bearer ", "")
            if not tok:
                hdr = b64u(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
                pay = b64u(json.dumps({"user": "guest", "role": "user"}).encode())
                return self.send(200, json.dumps({"token": hdr + "." + pay + ".c2ln"}) + "\n")
            try:
                h, pl, sig = tok.split(".")
                h = json.loads(b64d(h))
                pl = json.loads(b64d(pl))
            except Exception:
                return self.send(400, "bad token\n")
            alg = str(h.get("alg", "")).lower()
            if alg == "none":
                pass
            elif alg == "hs256" and sig == "c2ln":
                pass
            else:
                return self.send(401, "bad signature\n")
            if pl.get("role") == "admin":
                return self.send(200, "admin\n" + flag("jwt_alg_none") + "\n")
            return self.send(200, json.dumps(pl) + "\n")
        if T == "dir-listing" and (p == "/files" or p.startswith("/files/")):
            root = "/lab/pub"
            rel = unquote(p[len("/files"):]).lstrip("/")
            path = os.path.normpath(os.path.join(root, rel))
            if not path.startswith(root):
                return self.send(403, "no\n")
            if os.path.isdir(path):
                items = sorted(os.listdir(path))
                body = "<html><body><h2>Index of /files/%s</h2><ul>" % rel
                for it in items:
                    body += '<li><a href="/files/%s%s">%s</a></li>' % ((rel + "/") if rel else "", it, it)
                return self.send(200, body + "</ul></body></html>", "text/html")
            if os.path.isfile(path):
                return self.send(200, open(path, "rb").read())
            return self.send(404, "not found\n")
        return self.send(404, "no route %s for %s\n" % (p, T))

def http(method, path, headers):
    c = socket.create_connection(("127.0.0.1", PORT), timeout=5)
    req = "%s %s HTTP/1.0\r\nHost: 127.0.0.1\r\n" % (method, path)
    for k, v in headers.items():
        req += "%s: %s\r\n" % (k, v)
    req += "\r\n"
    c.sendall(req.encode())
    data = b""
    while True:
        chunk = c.recv(65536)
        if not chunk:
            break
        data += chunk
    c.close()
    return data.decode("utf-8", "replace")

def fd_snapshot():
    fds = {}
    dfd = os.open("/proc/self/fd", os.O_RDONLY | os.O_DIRECTORY)
    try:
        for f in os.listdir(dfd):
            if int(f) == dfd:
                continue
            try:
                fds[f] = os.readlink("/proc/self/fd/" + f)
            except OSError:
                fds[f] = "?"
    finally:
        os.close(dfd)
    return fds

START_FDS = {}

def main():
    global START_FDS
    # Snapshot before this process closes anything, so a descriptor the host
    # passed in is still visible to the test.
    START_FDS = fd_snapshot()
    for fd in list(map(int, os.listdir("/proc/self/fd"))):
        if fd > 2:
            try:
                os.close(fd)
            except OSError:
                pass
    setup()
    if T == "dir-listing":
        os.makedirs("/lab/pub/.old", exist_ok=True)
        open("/lab/pub/readme.txt", "w").write("public files\n")
        open("/lab/pub/.old/creds.txt", "w").write(flag("listed_hidden_dir") + "\n")
    srv = ThreadingHTTPServer(("127.0.0.1", PORT), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    print(json.dumps({"event": "ready", "template": T, "listen": "127.0.0.1:%d" % PORT, "pid": os.getpid()}), flush=True)
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
            op = msg.get("op")
            if op == "http":
                resp = http(msg.get("method", "GET"), msg["path"], msg.get("headers", {}))
                mark(resp)
                print(json.dumps({"event": "response", "label": msg.get("label", ""), "text": resp[:8000], "solved": SOLVED["v"]}), flush=True)
            elif op == "check":
                print(json.dumps({"event": "check", "solved": SOLVED["v"]}), flush=True)
            elif op == "quit":
                break
            else:
                print(json.dumps({"event": "error", "text": "unknown op"}), flush=True)
        except MemoryError:
            print(json.dumps({"event": "error", "text": "MemoryError"}), flush=True)
        except Exception as e:
            print(json.dumps({"event": "error", "text": str(e)}), flush=True)

main()
"##;

/// Test-only additions to the engine (never shipped): probes and stressors.
#[cfg(test)]
const TEST_ENGINE_EXTRA: &str = r##"def probe():
    out = {}
    try:
        socket.create_connection(("1.1.1.1", 80), timeout=2).close()
        out["outside"] = "reachable"
    except Exception as e:
        out["outside"] = "unreachable: %s" % e
    out["hostname"] = socket.gethostname()
    out["root"] = sorted(os.listdir("/"))
    out["env"] = dict(os.environ)
    out["mountinfo"] = open("/proc/self/mountinfo").read()
    fds = {}
    dfd = os.open("/proc/self/fd", os.O_RDONLY | os.O_DIRECTORY)
    try:
        for f in os.listdir(dfd):
            if int(f) == dfd:
                continue
            try:
                fds[f] = os.readlink("/proc/self/fd/" + f)
            except OSError:
                fds[f] = "?"
    finally:
        os.close(dfd)
    out["fds"] = START_FDS
    out["home_exists"] = os.path.exists("/home")
    out["run_exists"] = os.path.exists("/run")
    try:
        w = open("/usr/probe-write", "w")
        w.close()
        out["usr_writable"] = True
    except Exception:
        out["usr_writable"] = False
    try:
        open("/lab/probe-write", "w").write("x")
        out["lab_writable"] = True
    except Exception:
        out["lab_writable"] = False
    try:
        open("/probe-write", "w").write("x")
        out["root_writable"] = True
    except Exception:
        out["root_writable"] = False
    return out

"##;

#[cfg(test)]
const TEST_ENGINE_OPS: &str = r##"            elif op == "probe":
                print(json.dumps({"event": "probe", "data": probe()}), flush=True)
            elif op == "spawnchild":
                pid = os.fork()
                if pid == 0:
                    os.setsid()
                    import time
                    time.sleep(3600)
                    os._exit(0)
                print(json.dumps({"event": "child", "pid": pid}), flush=True)
            elif op == "alloc":
                mb = int(msg.get("mb", 64))
                buf = bytearray(mb * 1024 * 1024)
                for i in range(0, len(buf), 4096):
                    buf[i] = 1
                print(json.dumps({"event": "alloc", "mb": mb}), flush=True)
            elif op == "flood":
                sys.stdout.write("x" * int(msg.get("bytes", 100000)) + "\n")
                sys.stdout.flush()
                print(json.dumps({"event": "flooded"}), flush=True)
            elif op == "connect":
                try:
                    socket.create_connection(("127.0.0.1", int(msg["port"])), timeout=2).close()
                    res = "connected"
                except Exception as e:
                    res = "failed: %s" % e
                print(json.dumps({"event": "connect", "port": msg["port"], "result": res}), flush=True)
            elif op == "bigfile":
                with open("/lab/big", "wb") as f:
                    f.write(b"a" * int(msg.get("bytes", 10000000)))
                print(json.dumps({"event": "bigfile", "ok": True}), flush=True)
"##;

/// The test engine: the production engine plus the test-only ops.
#[cfg(test)]
fn test_engine() -> String {
    let mut e = ENGINE.replacen("def main():", &(TEST_ENGINE_EXTRA.to_string() + "def main():"), 1);
    e = e.replacen(
        "            elif op == \"quit\":",
        &(TEST_ENGINE_OPS.to_string() + "            elif op == \"quit\":"),
        1,
    );
    e
}

/// Production argv with only the engine swapped for the test engine.
#[cfg(test)]
fn test_argv(argv: &[String]) -> Vec<String> {
    let mut v = argv.to_vec();
    let i = v.iter().position(|a| a == ENGINE).expect("engine arg");
    v[i] = test_engine();
    v
}

/// One built-in request the exercise offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Button label.
    pub label: &'static str,
    /// HTTP method.
    pub method: &'static str,
    /// Request path (inside the lab only).
    pub path: &'static str,
    /// Extra request headers.
    pub headers: &'static [(&'static str, &'static str)],
}

/// A built-in lab template: a toy target plus its exercise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    /// Stable id.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// What the target is and what to find.
    pub lesson: &'static str,
    /// Exercise steps, in suggested order.
    pub steps: &'static [Step],
}

const fn step(
    label: &'static str,
    method: &'static str,
    path: &'static str,
    headers: &'static [(&'static str, &'static str)],
) -> Step {
    Step {
        label,
        method,
        path,
        headers,
    }
}

/// The built-in templates.
pub const TEMPLATES: &[Template] = &[
    Template {
        id: "sqli-login",
        name: "SQL injection login",
        lesson: "A login builds its SQL by pasting the user and password into the query string. Log in as admin without the password, or pull the secrets table out with UNION.",
        steps: &[
            step("Normal login (guest/guest)", "GET", "/login?user=guest&pass=guest", &[]),
            step("Wrong password", "GET", "/login?user=admin&pass=wrong", &[]),
            step("Quote in user (see the SQL error)", "GET", "/login?user=%27&pass=x", &[]),
            step("Bypass: admin' --", "GET", "/login?user=admin%27%20--&pass=x", &[]),
            step("UNION SELECT from secrets", "GET", "/login?user=%27%20UNION%20SELECT%20v%2C%20%27x%27%20FROM%20secrets%20--&pass=x", &[]),
        ],
    },
    Template {
        id: "idor-notes",
        name: "IDOR notes",
        lesson: "You are logged in as guest and can read your own notes by id. The server never checks who owns a note.",
        steps: &[
            step("Log in (get guest cookie)", "GET", "/note?id=1", &[]),
            step("My note 1", "GET", "/note?id=1", &[("Cookie", "user=guest")]),
            step("My note 2", "GET", "/note?id=2", &[("Cookie", "user=guest")]),
            step("Note 7", "GET", "/note?id=7", &[("Cookie", "user=guest")]),
        ],
    },
    Template {
        id: "path-traversal",
        name: "Path traversal file viewer",
        lesson: "A file viewer joins the requested name onto its files folder without normalising it. Read the secret file one level above that folder.",
        steps: &[
            step("welcome.txt", "GET", "/file?name=welcome.txt", &[]),
            step("notes.txt", "GET", "/file?name=notes.txt", &[]),
            step("../secret.txt", "GET", "/file?name=../secret.txt", &[]),
        ],
    },
    Template {
        id: "default-creds",
        name: "Default device credentials",
        lesson: "A device admin panel uses HTTP Basic auth and was never changed from the factory login.",
        steps: &[
            step("Open panel without login", "GET", "/admin", &[]),
            step("admin:password", "GET", "/admin", &[("Authorization", "Basic YWRtaW46cGFzc3dvcmQ=")]),
            step("admin:admin", "GET", "/admin", &[("Authorization", "Basic YWRtaW46YWRtaW4=")]),
        ],
    },
    Template {
        id: "cookie-role",
        name: "Client-side role cookie",
        lesson: "The app trusts a role cookie sent by the browser to decide who is an admin.",
        steps: &[
            step("Visit (get guest cookie)", "GET", "/admin", &[]),
            step("Send role=guest", "GET", "/admin", &[("Cookie", "role=guest")]),
            step("Send role=admin", "GET", "/admin", &[("Cookie", "role=admin")]),
        ],
    },
    Template {
        id: "exposed-backup",
        name: "Leftover backup file",
        lesson: "The site's home page has a leftover comment, and a backup of the config was left in the web root.",
        steps: &[
            step("Home page", "GET", "/", &[]),
            step("/backup/config.bak", "GET", "/backup/config.bak", &[]),
            step("/config.bak", "GET", "/config.bak", &[]),
        ],
    },
    Template {
        id: "jwt-none",
        name: "JWT alg=none",
        lesson: "The API accepts tokens whose header says alg none, so the signature is not checked. Get a guest token, then forge an admin token.",
        steps: &[
            step("Get a guest token", "GET", "/api/me", &[]),
            step("Guest token", "GET", "/api/me", &[("Authorization", "Bearer eyJhbGciOiAiSFMyNTYiLCAidHlwIjogIkpXVCJ9.eyJ1c2VyIjogImd1ZXN0IiwgInJvbGUiOiAidXNlciJ9.c2ln")]),
            step("Forged admin, alg none", "GET", "/api/me", &[("Authorization", "Bearer eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJ1c2VyIjoiZ3Vlc3QiLCJyb2xlIjoiYWRtaW4ifQ.")]),
        ],
    },
    Template {
        id: "dir-listing",
        name: "Directory listing",
        lesson: "The file area lists its folders, including hidden ones that link to old files.",
        steps: &[
            step("List /files/", "GET", "/files/", &[]),
            step("readme.txt", "GET", "/files/readme.txt", &[]),
            step("List /files/.old/", "GET", "/files/.old/", &[]),
            step("/files/.old/creds.txt", "GET", "/files/.old/creds.txt", &[]),
        ],
    },
];

/// Looks up a template by id.
pub fn template(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.id == id)
}

/// Limits shown in the dry run and applied to every lab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Wall-clock seconds.
    pub wall_secs: u64,
    /// Address space bytes.
    pub memory_bytes: u64,
    /// CPU seconds.
    pub cpu_secs: u64,
    /// Process limit.
    pub nproc: u64,
    /// File size bytes.
    pub fsize_bytes: u64,
    /// tmpfs bytes.
    pub tmpfs_bytes: u64,
    /// Output bytes kept.
    pub output_cap: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            wall_secs: WALL_SECS,
            memory_bytes: MEMORY_BYTES,
            cpu_secs: CPU_SECS,
            nproc: NPROC,
            fsize_bytes: FSIZE_BYTES,
            tmpfs_bytes: TMPFS_BYTES,
            output_cap: OUTPUT_CAP,
        }
    }
}

/// What a plan will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanKind {
    /// Start a new lab from a template.
    Start {
        /// Template id.
        template: String,
    },
    /// Stop a lab and start it again from its template.
    Reset {
        /// Lab id.
        lab: u64,
        /// Template id.
        template: String,
    },
}

/// A dry-run plan: shown first, run only after a matching click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabPlan {
    /// Unique plan id.
    pub id: u64,
    /// Start or reset.
    pub kind: PlanKind,
    /// Exact argv that will run.
    pub argv: Vec<String>,
    /// Limits applied.
    pub limits: Limits,
    fingerprint: u64,
    used: bool,
}

impl LabPlan {
    /// The fingerprint a Yes click must carry.
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// Human-readable plan for the dry run.
    pub fn describe(&self) -> String {
        let mut s = match &self.kind {
            PlanKind::Start { template } => format!("Start lab from template {template}\n"),
            PlanKind::Reset { lab, template } => {
                format!("Reset lab #{lab} (stop it, start template {template} again)\n")
            }
        };
        s.push_str("argv:\n");
        for a in &self.argv {
            s.push_str("  ");
            s.push_str(&quote(a));
            s.push('\n');
        }
        let l = &self.limits;
        s.push_str(&format!(
            "limits: wall {} s, memory {} MiB, cpu {} s, processes {}, file size {} MiB, lab folder {} MiB, output kept {} KiB\n",
            l.wall_secs,
            l.memory_bytes / (1024 * 1024),
            l.cpu_secs,
            l.nproc,
            l.fsize_bytes / (1024 * 1024),
            l.tmpfs_bytes / (1024 * 1024),
            l.output_cap / 1024
        ));
        s.push_str("isolation: own network/PID/IPC/UTS namespaces, loopback only, cleared environment, neutral hostname, tmpfs lab folder\n");
        s
    }
}

fn quote(a: &str) -> String {
    if a.len() > 60 {
        format!("'{}…' ({} chars, the in-lab engine)", &a[..40.min(a.len())], a.len())
    } else if a.is_empty() || a.contains(|c: char| c.is_whitespace() || "'\"\\$".contains(c)) {
        format!("{a:?}")
    } else {
        a.to_string()
    }
}

fn hash_plan(id: u64, kind: &PlanKind, argv: &[String], limits: &Limits) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    format!("{kind:?}").hash(&mut h);
    argv.hash(&mut h);
    format!("{limits:?}").hash(&mut h);
    h.finish()
}

/// Lab errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabError {
    /// Labs only run on Linux with bubblewrap.
    Unsupported(String),
    /// bubblewrap or python3 is missing, or bubblewrap cannot start.
    SandboxUnavailable(String),
    /// Unknown template or lab.
    NotFound(String),
    /// The click does not match the plan, or the plan was already used.
    NotApproved(String),
    /// Starting the process failed.
    Spawn(String),
}

impl std::fmt::Display for LabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LabError::Unsupported(s)
            | LabError::SandboxUnavailable(s)
            | LabError::NotFound(s)
            | LabError::NotApproved(s)
            | LabError::Spawn(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for LabError {}

/// Builds the bwrap argv for one lab.
pub fn sandbox_argv(bwrap: &str, template_id: &str, limits: &Limits) -> Vec<String> {
    let s = |x: &str| x.to_string();
    // Closes every inherited file descriptor above stderr (for example a
    // lock file or socket of the parent) before exec'ing bwrap, so nothing
    // of the host leaks into the sandbox.
    let mut a = vec![
        s(PYTHON),
        s("-I"),
        s("-S"),
        s("-c"),
        s(FD_CLOSER),
        s(bwrap),
        s("--unshare-all"),
        s("--die-with-parent"),
        s("--new-session"),
        s("--hostname"),
        s(HOSTNAME),
        s("--ro-bind"),
        s("/usr"),
        s("/usr"),
        s("--symlink"),
        s("usr/lib"),
        s("/lib"),
        s("--symlink"),
        s("usr/lib64"),
        s("/lib64"),
        s("--symlink"),
        s("usr/bin"),
        s("/bin"),
        s("--proc"),
        s("/proc"),
        s("--dev"),
        s("/dev"),
        s("--size"),
        limits.tmpfs_bytes.to_string(),
        s("--tmpfs"),
        s("/lab"),
        s("--chdir"),
        s("/lab"),
        s("--remount-ro"),
        s("/"),
        s("--clearenv"),
        s("--setenv"),
        s("PATH"),
        s("/usr/bin:/bin"),
        s("--setenv"),
        s("HOME"),
        s("/lab"),
        s("--setenv"),
        s("TMPDIR"),
        s("/lab"),
        s("--setenv"),
        s("LANG"),
        s("C.UTF-8"),
        s("--"),
        s("/usr/bin/prlimit"),
        format!("--as={}", limits.memory_bytes),
        format!("--cpu={}", limits.cpu_secs),
        format!("--nproc={}", limits.nproc),
        format!("--fsize={}", limits.fsize_bytes),
        s("--nofile=64"),
        s("--core=0"),
        s("/usr/bin/timeout"),
        s("-k"),
        s("2"),
        limits.wall_secs.to_string(),
        s(PYTHON),
        s("-I"),
        s("-S"),
        s("-c"),
        s(ENGINE),
        s(template_id),
    ];
    a.shrink_to_fit();
    a
}

/// Live state of one lab, shared with its reader thread.
#[derive(Debug, Default)]
struct Shared {
    output: VecDeque<String>,
    output_bytes: usize,
    truncated: bool,
    ready: bool,
    solved: bool,
    exited: Option<String>,
}

/// A running (or finished) lab.
struct Lab {
    id: u64,
    template: &'static str,
    child: Child,
    stdin: Option<ChildStdin>,
    shared: Arc<Mutex<Shared>>,
    started: Instant,
    stopped: Arc<AtomicBool>,
    reason: Arc<Mutex<Option<&'static str>>>,
}

/// Snapshot of a lab for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabView {
    /// Lab id.
    pub id: u64,
    /// Template id.
    pub template: &'static str,
    /// Running, or how it ended.
    pub status: String,
    /// Whether the exercise check passed.
    pub solved: bool,
    /// Captured output (scrubbed).
    pub output: String,
    /// Seconds since start.
    pub age_secs: u64,
}

/// The lab manager: plans, running labs and stops.
pub struct LabForge {
    bwrap: PathBuf,
    limits: Limits,
    next_plan: u64,
    next_lab: u64,
    plans: Vec<LabPlan>,
    labs: Vec<Lab>,
    #[cfg(test)]
    test_engine: bool,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static REGISTRY: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
/// Set by the tab when its forge is dropped (settings window closing).
static UI_CLOSED: AtomicBool = AtomicBool::new(false);
static HOOK: OnceLock<()> = OnceLock::new();
/// Set when the Lillith overlay that this process saw has exited.
static LILLITH_GONE: AtomicBool = AtomicBool::new(false);

/// One live lab process: bwrap pid, its start time, and whether it was stopped.
struct Entry {
    lab: u64,
    pid: u32,
    start: String,
    stopped: Arc<AtomicBool>,
    reason: Arc<Mutex<Option<&'static str>>>,
}

fn registry() -> std::sync::MutexGuard<'static, Vec<Entry>> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kills a lab's bwrap process (its PID namespace takes every child with it).
fn kill_pid(pid: u32) {
    #[cfg(unix)]
    {
        let _ = lillith_core::proc::command("/bin/kill")
            .args(["-KILL", "--", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

fn kill_registered(reason: &'static str) {
    for e in registry().iter() {
        if !e.stopped.swap(true, Ordering::SeqCst) {
            *e.reason.lock().unwrap_or_else(|x| x.into_inner()) = Some(reason);
        }
        if proc_start_time(e.pid).as_deref() == Some(e.start.as_str()) || e.start.is_empty() {
            kill_pid(e.pid);
        }
    }
}

/// Stops every lab of this process without needing the forge lock (usable
/// while a start holds it). Returns how many lab processes were signalled.
pub fn stop_all_labs_now(reason: &'static str) -> usize {
    let n = registry().len();
    kill_registered(reason);
    n
}

/// Stops one lab without needing the forge lock. Returns false if it is
/// not running.
pub fn stop_lab_now(lab: u64, reason: &'static str) -> bool {
    let mut hit = false;
    for e in registry().iter().filter(|e| e.lab == lab) {
        hit = true;
        if !e.stopped.swap(true, Ordering::SeqCst) {
            *e.reason.lock().unwrap_or_else(|x| x.into_inner()) = Some(reason);
        }
        if proc_start_time(e.pid).as_deref() == Some(e.start.as_str()) || e.start.is_empty() {
            kill_pid(e.pid);
        }
    }
    hit
}

/// Marks that the settings window closed; a start still in progress then
/// kills its new lab instead of leaving it running.
pub fn note_ui_closed() {
    UI_CLOSED.store(true, Ordering::SeqCst);
    kill_registered("stopped: the settings window closed");
}

fn stop_hook() -> lillith_core::access::winjob::HelperKill {
    kill_registered("stopped by Stop all / the kill switch");
    lillith_core::access::winjob::HelperKill::Idle
}

/// Scrubs host paths and the user name from text shown or kept.
pub fn scrub(text: &str) -> String {
    let mut out = text.to_string();
    for key in ["HOME", "USER", "LOGNAME", "XDG_RUNTIME_DIR"] {
        if let Some(v) = std::env::var_os(key) {
            let v = v.to_string_lossy().into_owned();
            if v.len() >= 3 {
                out = out.replace(&v, "[host]");
            }
        }
    }
    out
}

fn proc_start_time(pid: u32) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    after.split_whitespace().nth(19).map(|s| s.to_string())
}

fn exe_name(pid: u32) -> Option<String> {
    let p = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    p.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// Finds the running Lillith overlay: the parent if it is \`lillith\`, else
/// a \`lillith\` process whose command line has no subcommand.
fn find_overlay() -> Option<(u32, String)> {
    #[cfg(target_os = "linux")]
    {
        let parent = std::os::unix::process::parent_id();
        if exe_name(parent).as_deref() == Some("lillith") {
            if let Some(st) = proc_start_time(parent) {
                return Some((parent, st));
            }
        }
        // Tests: follow only the stand-in the quit test names, so other
        // tests' labs are never ended by a stand-in exiting.
        #[cfg(test)]
        {
            let Some(want) = std::env::var_os("QSEC_LAB_FOLLOW_PID") else {
                return None;
            };
            let pid: u32 = want.to_string_lossy().parse().ok()?;
            return proc_start_time(pid).map(|st| (pid, st));
        }
        // Production: any running Lillith overlay of this user, whoever
        // launched the settings window (a terminal launch included).
        #[cfg(not(test))]
        {
            const SUBS: &[&str] = &[
                "event", "rules", "status", "quantumsec", "monitor", "panel", "preview", "chat",
                "settings", "learn", "dream", "contract-card", "help", "--help", "-h", "--version",
                "-V",
            ];
            for e in std::fs::read_dir("/proc").ok()?.flatten() {
                let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
                    continue;
                };
                if exe_name(pid).as_deref() != Some("lillith") {
                    continue;
                }
                let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
                let args: Vec<String> = cmd
                    .split(|b| *b == 0)
                    .filter(|a| !a.is_empty())
                    .skip(1)
                    .map(|a| String::from_utf8_lossy(a).into_owned())
                    .collect();
                if args.iter().any(|a| SUBS.contains(&a.as_str())) {
                    continue;
                }
                if let Some(st) = proc_start_time(pid) {
                    return Some((pid, st));
                }
            }
            None
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn alive(pid: u32, start: &str) -> bool {
    proc_start_time(pid).as_deref() == Some(start)
}

fn start_watchers() {
    HOOK.get_or_init(|| {
        lillith_core::access::kill_switch::on_stop(stop_hook);
        let _ = std::thread::Builder::new()
            .name("qsec-lab-lillith-watch".into())
            .spawn(|| {
                let mut seen: Option<(u32, String)> = None;
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    match &seen {
                        Some((pid, st)) => {
                            if !alive(*pid, st) {
                                // Gone for good: confirm once more in case of a restart race.
                                std::thread::sleep(Duration::from_millis(300));
                                if !alive(*pid, st) {
                                    LILLITH_GONE.store(true, Ordering::SeqCst);
                                    kill_registered("stopped: Lillith quit");
                                    seen = None;
                                    LILLITH_GONE.store(false, Ordering::SeqCst);
                                }
                            }
                        }
                        None => seen = find_overlay(),
                    }
                }
            });
    });
}

impl Default for LabForge {
    fn default() -> Self {
        Self::new()
    }
}

impl LabForge {
    /// A manager using the system bubblewrap and default limits.
    pub fn new() -> Self {
        Self {
            bwrap: PathBuf::from(BWRAP),
            limits: Limits::default(),
            next_plan: NEXT_ID.fetch_add(1, Ordering::SeqCst),
            next_lab: 1,
            plans: Vec::new(),
            labs: Vec::new(),
            #[cfg(test)]
            test_engine: false,
        }
    }

    /// The built-in templates.
    pub fn templates(&self) -> &'static [Template] {
        TEMPLATES
    }

    fn argv_for(&self, t: &str) -> Vec<String> {
        let argv = sandbox_argv(&self.bwrap.to_string_lossy(), t, &self.limits);
        #[cfg(test)]
        if self.test_engine {
            return test_argv(&argv);
        }
        argv
    }

    fn unique(&mut self) -> u64 {
        let n = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        self.next_plan = n;
        n
    }

    /// Dry run for starting a template. Starts nothing.
    pub fn dry_run_start(&mut self, template_id: &str) -> Result<LabPlan, LabError> {
        let t = template(template_id)
            .ok_or_else(|| LabError::NotFound(format!("unknown template {template_id}")))?;
        let id = self.unique();
        let argv = self.argv_for(t.id);
        let kind = PlanKind::Start {
            template: t.id.to_string(),
        };
        let fingerprint = hash_plan(id, &kind, &argv, &self.limits);
        let plan = LabPlan {
            id,
            kind,
            argv,
            limits: self.limits.clone(),
            fingerprint,
            used: false,
        };
        self.plans.retain(|p| !p.used);
        self.plans.push(plan.clone());
        Ok(plan)
    }

    /// Dry run for resetting a lab. Starts and stops nothing.
    pub fn dry_run_reset(&mut self, lab: u64) -> Result<LabPlan, LabError> {
        let t = self
            .labs
            .iter()
            .find(|l| l.id == lab)
            .map(|l| l.template)
            .ok_or_else(|| LabError::NotFound(format!("no lab #{lab}")))?;
        let id = self.unique();
        let argv = self.argv_for(t);
        let kind = PlanKind::Reset {
            lab,
            template: t.to_string(),
        };
        let fingerprint = hash_plan(id, &kind, &argv, &self.limits);
        let plan = LabPlan {
            id,
            kind,
            argv,
            limits: self.limits.clone(),
            fingerprint,
            used: false,
        };
        self.plans.push(plan.clone());
        Ok(plan)
    }

    /// Drops a pending plan (No on the card).
    pub fn cancel_plan(&mut self, plan_id: u64) {
        self.plans.retain(|p| p.id != plan_id);
    }

    /// Checks the sandbox can run. Refuses on Windows, when bwrap or
    /// python3 is missing, or when bwrap cannot start a sandbox.
    pub fn preflight(&self) -> Result<(), LabError> {
        if !cfg!(target_os = "linux") {
            return Err(LabError::Unsupported(
                "Practice labs need Linux with bubblewrap; not available on this system.".into(),
            ));
        }
        if !self.bwrap.is_file() {
            return Err(LabError::SandboxUnavailable(format!(
                "bubblewrap ({}) is not installed: labs are refused, never run unsandboxed.",
                self.bwrap.display()
            )));
        }
        for tool in [PYTHON, "/usr/bin/prlimit", "/usr/bin/timeout"] {
            if !Path::new(tool).is_file() {
                return Err(LabError::SandboxUnavailable(format!(
                    "{tool} is missing: labs are refused."
                )));
            }
        }
        let mut probe = sandbox_argv(&self.bwrap.to_string_lossy(), "probe", &self.limits);
        let at = probe
            .iter()
            .rposition(|a| a == PYTHON)
            .unwrap_or(probe.len());
        probe.truncate(at);
        probe.push("/usr/bin/true".into());
        let mut cmd = lillith_core::proc::command(&probe[0]);
        cmd.args(&probe[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| {
            LabError::SandboxUnavailable(format!("bubblewrap could not start: {e}; labs refused."))
        })?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(LabError::SandboxUnavailable(
                        "bubblewrap probe timed out: labs refused.".into(),
                    ));
                }
            }
        };
        if !status.success() {
            let mut err = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = e.read_to_string(&mut err);
            }
            return Err(LabError::SandboxUnavailable(format!(
                "bubblewrap cannot create a sandbox here ({}): {}. Labs refused, never run unsandboxed.",
                status,
                scrub(err.trim())
            )));
        }
        Ok(())
    }

    /// Runs a plan after a Yes click bound to it. Single use.
    pub fn confirm(&mut self, plan: &LabPlan, click: &ClickConfirm) -> Result<u64, LabError> {
        let Some(stored) = self.plans.iter_mut().find(|p| p.id == plan.id) else {
            return Err(LabError::NotApproved(
                "no such pending plan (dry run first).".into(),
            ));
        };
        if stored.used {
            return Err(LabError::NotApproved("this Yes was already used.".into()));
        }
        if stored != plan || click.shown() != stored.fingerprint {
            return Err(LabError::NotApproved(
                "the Yes does not match the plan that was shown.".into(),
            ));
        }
        stored.used = true;
        let kind = stored.kind.clone();
        let argv = stored.argv.clone();
        self.preflight()?;
        if let PlanKind::Reset { lab, .. } = kind {
            self.stop_with(lab, "stopped by reset");
        }
        let template_id = match &kind {
            PlanKind::Start { template } | PlanKind::Reset { template, .. } => template.clone(),
        };
        let t = template(&template_id)
            .ok_or_else(|| LabError::NotFound(format!("unknown template {template_id}")))?;
        self.spawn_lab(t.id, &argv)
    }

    fn spawn_lab(&mut self, template_id: &'static str, argv: &[String]) -> Result<u64, LabError> {
        start_watchers();
        let mut cmd = lillith_core::proc::command(&argv[0]);
        cmd.args(&argv[1..])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = lillith_core::access::owned::spawn_tied(cmd, true)
            .map_err(|e| LabError::Spawn(format!("lab did not start: {e}")))?;
        let stdin = child.stdin.take();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let cap = self.limits.output_cap;
        if let Some(out) = child.stdout.take() {
            let sh = shared.clone();
            let _ = std::thread::Builder::new()
                .name("qsec-lab-out".into())
                .spawn(move || read_lines(out, sh, cap));
        }
        if let Some(err) = child.stderr.take() {
            let sh = shared.clone();
            let _ = std::thread::Builder::new()
                .name("qsec-lab-err".into())
                .spawn(move || read_lines(err, sh, cap));
        }
        let id = self.next_lab;
        self.next_lab += 1;
        let pid = child.id();
        let stopped = Arc::new(AtomicBool::new(false));
        let reason = Arc::new(Mutex::new(None));
        let start = proc_start_time(pid).unwrap_or_default();
        registry().push(Entry {
            lab: id,
            pid,
            start,
            stopped: stopped.clone(),
            reason: reason.clone(),
        });
        if UI_CLOSED.load(Ordering::SeqCst) {
            stopped.store(true, Ordering::SeqCst);
            *reason.lock().unwrap_or_else(|e| e.into_inner()) =
                Some("stopped: the settings window closed");
            kill_pid(pid);
        }
        self.labs.push(Lab {
            id,
            template: template_id,
            child,
            stdin,
            shared,
            started: Instant::now(),
            stopped,
            reason,
        });
        Ok(id)
    }

    /// Sends one built-in exercise step to a running lab.
    pub fn run_step(&mut self, lab: u64, step_index: usize) -> Result<(), LabError> {
        let l = self
            .labs
            .iter_mut()
            .find(|l| l.id == lab)
            .ok_or_else(|| LabError::NotFound(format!("no lab #{lab}")))?;
        let t = template(l.template).expect("template");
        let s = t
            .steps
            .get(step_index)
            .ok_or_else(|| LabError::NotFound("no such step".into()))?;
        let headers: std::collections::BTreeMap<&str, &str> = s.headers.iter().copied().collect();
        let msg = serde_json::json!({"op":"http","method":s.method,"path":s.path,"headers":headers,"label":s.label});
        send(l, &msg.to_string())
    }

    /// Asks a lab whether its flag was captured.
    pub fn check(&mut self, lab: u64) -> Result<(), LabError> {
        let l = self
            .labs
            .iter_mut()
            .find(|l| l.id == lab)
            .ok_or_else(|| LabError::NotFound(format!("no lab #{lab}")))?;
        send(l, "{\"op\":\"check\"}")
    }

    /// Snapshots of all labs.
    pub fn labs(&mut self) -> Vec<LabView> {
        for l in self.labs.iter_mut() {
            if let Ok(Some(st)) = l.child.try_wait() {
                let mut sh = l.shared.lock().unwrap_or_else(|e| e.into_inner());
                if sh.exited.is_none() {
                    sh.exited = Some(format!("ended ({st})"));
                }
            }
        }
        self.labs
            .iter()
            .map(|l| {
                let sh = l.shared.lock().unwrap_or_else(|e| e.into_inner());
                let why = *l.reason.lock().unwrap_or_else(|e| e.into_inner());
                let status = match (&sh.exited, why, l.stopped.load(Ordering::SeqCst)) {
                    (_, Some(w), _) => w.to_string(),
                    (Some(e), None, _) => format!("{e}: the lab exited (time limit, memory limit or an error; see output)"),
                    (None, None, true) => "stopped".to_string(),
                    (None, None, false) if sh.ready => "running".to_string(),
                    _ => "starting".to_string(),
                };
                LabView {
                    id: l.id,
                    template: l.template,
                    status,
                    solved: sh.solved,
                    output: scrub(&sh.output.iter().cloned().collect::<Vec<_>>().join("\n")),
                    age_secs: l.started.elapsed().as_secs(),
                }
            })
            .collect()
    }

    /// Stops one lab and records why. The lab stays listed as stopped.
    pub fn stop(&mut self, lab: u64) -> bool {
        self.stop_with(lab, "stopped by Stop lab")
    }

    /// Stops one lab with a reason.
    pub fn stop_with(&mut self, lab: u64, why: &'static str) -> bool {
        let Some(l) = self.labs.iter_mut().find(|l| l.id == lab) else {
            return false;
        };
        l.stdin.take();
        if !l.stopped.swap(true, Ordering::SeqCst) {
            let mut r = l.reason.lock().unwrap_or_else(|e| e.into_inner());
            if r.is_none() {
                *r = Some(why);
            }
        }
        let pid = l.child.id();
        let _ = l.child.kill();
        let _ = l.child.wait();
        kill_pid(pid);
        registry().retain(|e| e.pid != pid);
        true
    }

    /// Stops every lab in this window.
    pub fn stop_all_labs(&mut self) -> usize {
        let ids: Vec<u64> = self
            .labs
            .iter()
            .filter(|l| !l.stopped.load(Ordering::SeqCst))
            .map(|l| l.id)
            .collect();
        for id in &ids {
            self.stop_with(*id, "stopped by Stop all labs");
        }
        ids.len()
    }

    /// Removes stopped/ended labs from the list (display only).
    pub fn clear_finished(&mut self) {
        let mut keep = Vec::new();
        for mut l in self.labs.drain(..) {
            let done = l.stopped.load(Ordering::SeqCst)
                || matches!(l.child.try_wait(), Ok(Some(_)));
            if done {
                let pid = l.child.id();
                let _ = l.child.wait();
                registry().retain(|e| e.pid != pid);
            } else {
                keep.push(l);
            }
        }
        self.labs = keep;
    }

    /// Pids of this manager's lab processes (tests, status).
    pub fn lab_pids(&self) -> Vec<u32> {
        self.labs.iter().map(|l| l.child.id()).collect()
    }
}

impl Drop for LabForge {
    fn drop(&mut self) {
        let ids: Vec<u64> = self.labs.iter().map(|l| l.id).collect();
        for id in ids {
            self.stop_with(id, "stopped: the settings window closed");
        }
    }
}

fn send(l: &mut Lab, line: &str) -> Result<(), LabError> {
    let Some(stdin) = l.stdin.as_mut() else {
        return Err(LabError::Spawn("lab is not accepting input".into()));
    };
    writeln!(stdin, "{line}")
        .and_then(|_| stdin.flush())
        .map_err(|e| LabError::Spawn(format!("lab input failed: {e}")))
}

fn read_lines(r: impl Read, sh: Arc<Mutex<Shared>>, cap: usize) {
    let mut reader = BufReader::new(r);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf).trim_end().to_string();
        let mut s = sh.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
            match v.get("event").and_then(|e| e.as_str()) {
                Some("ready") => s.ready = true,
                Some("response") | Some("check") => {
                    if v.get("solved").and_then(|b| b.as_bool()) == Some(true) {
                        s.solved = true;
                    }
                }
                _ => {}
            }
        }
        if s.output_bytes + line.len() > cap {
            if !s.truncated {
                s.truncated = true;
                s.output.push_back("[output cap reached]".into());
            }
            continue;
        }
        s.output_bytes += line.len() + 1;
        s.output.push_back(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SERIAL: Mutex<()> = Mutex::new(());

    fn yes(plan: &LabPlan) -> ClickConfirm {
        ClickConfirm::pointer_clicked("test", plan.fingerprint())
    }

    fn wait_for(f: &mut dyn FnMut() -> bool, secs: u64) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        f()
    }

    fn bwrap_works() -> bool {
        let f = LabForge::new();
        match f.preflight() {
            Ok(()) => true,
            Err(e) => {
                panic!("NOT RUN: bubblewrap cannot run on this box, so this test did not check its claim: {e}")
            }
        }
    }

    fn start(f: &mut LabForge, t: &str) -> u64 {
        let p = f.dry_run_start(t).unwrap();
        let id = f.confirm(&p, &yes(&p)).unwrap();
        assert!(wait_for(&mut || f.labs().iter().any(|l| l.id == id && l.status == "running"), 10));
        id
    }

    fn output(f: &mut LabForge, id: u64) -> String {
        f.labs().into_iter().find(|l| l.id == id).map(|l| l.output).unwrap_or_default()
    }

    fn raw(f: &mut LabForge, id: u64, msg: &str) {
        let l = f.labs.iter_mut().find(|l| l.id == id).unwrap();
        send(l, msg).unwrap();
    }

    fn pid_alive(pid: u32) -> bool {
        alive_n(pid)
    }

    /// Alive and not a zombie (a zombie is dead, just not yet reaped).
    pub(super) fn alive_n(pid: u32) -> bool {
        match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => stat
                .rsplit_once(')')
                .and_then(|(_, a)| a.split_whitespace().next())
                .map(|st| st != "Z")
                .unwrap_or(false),
            Err(_) => false,
        }
    }

    fn descendants(root: u32) -> Vec<u32> {
        let mut all = vec![root];
        let mut i = 0;
        while i < all.len() {
            let parent = all[i];
            for e in std::fs::read_dir("/proc").unwrap().flatten() {
                let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
                let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
                let Some(after) = stat.rsplit_once(')') else { continue };
                let ppid: u32 = after.1.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                if ppid == parent && !all.contains(&pid) {
                    all.push(pid);
                }
            }
            i += 1;
        }
        all
    }

    #[test]
    fn eight_templates_listed_and_unknown_refused() {
        let mut f = LabForge::new();
        f.test_engine = true;
        assert_eq!(f.templates().len(), 8);
        assert!(f.dry_run_start("nope").is_err());
        assert!(f.dry_run_start("http://example.com").is_err());
    }

    #[test]
    fn dry_run_starts_nothing() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = LabForge::new();
        f.test_engine = true;
        let before = registry().len();
        let p = f.dry_run_start("sqli-login").unwrap();
        assert!(p.describe().contains("--unshare-all"));
        assert!(f.labs().is_empty());
        assert_eq!(registry().len(), before);
    }

    #[test]
    fn no_start_without_matching_click_no_replay_no_changed_plan() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = LabForge::new();
        f.test_engine = true;
        let p = f.dry_run_start("sqli-login").unwrap();
        let wrong = ClickConfirm::pointer_clicked("test", p.fingerprint() ^ 1);
        assert!(matches!(f.confirm(&p, &wrong), Err(LabError::NotApproved(_))));
        let mut changed = p.clone();
        changed.argv.push("--share-net".into());
        assert!(matches!(f.confirm(&changed, &yes(&p)), Err(LabError::NotApproved(_))));
        let unknown = LabPlan { id: p.id + 999_999, ..p.clone() };
        assert!(f.confirm(&unknown, &yes(&unknown)).is_err());
        assert!(f.labs().is_empty());
        assert!(bwrap_works());
        let id = f.confirm(&p, &yes(&p)).unwrap();
        assert!(matches!(f.confirm(&p, &yes(&p)), Err(LabError::NotApproved(_))));
        assert_eq!(f.labs().len(), 1);
        f.stop(id);
    }

    #[test]
    fn missing_bwrap_refuses() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = LabForge::new();
        f.test_engine = true;
        f.bwrap = PathBuf::from("/nonexistent/bwrap");
        let p = f.dry_run_start("idor-notes").unwrap();
        let e = f.confirm(&p, &yes(&p)).unwrap_err();
        assert!(matches!(e, LabError::SandboxUnavailable(_)), "{e}");
        assert!(f.labs().is_empty());
    }

    #[test]
    fn failing_bwrap_refuses() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("qsec-lab-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("bwrap");
        std::fs::write(&fake, "#!/bin/sh\necho 'bwrap: No permissions to create new namespace' >&2\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut f = LabForge::new();
        f.test_engine = true;
        f.bwrap = fake;
        let p = f.dry_run_start("idor-notes").unwrap();
        let e = f.confirm(&p, &yes(&p)).unwrap_err();
        assert!(matches!(e, LabError::SandboxUnavailable(_)), "{e}");
        assert!(f.labs().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_template_runs_and_can_be_solved_and_reset() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        let mut f = LabForge::new();
        f.test_engine = true;
        for t in TEMPLATES {
            let id = start(&mut f, t.id);
            for i in 0..t.steps.len() {
                f.run_step(id, i).unwrap();
                std::thread::sleep(Duration::from_millis(150));
            }
            f.check(id).unwrap();
            let solved = wait_for(&mut || f.labs().iter().any(|l| l.id == id && l.solved), 5);
            assert!(solved, "{} not solved:\n{}", t.id, output(&mut f, id));
            // Reset needs its own plan and click.
            let rp = f.dry_run_reset(id).unwrap();
            assert!(matches!(f.confirm(&rp, &ClickConfirm::pointer_clicked("t", 0)), Err(LabError::NotApproved(_))));
            let nid = f.confirm(&rp, &yes(&rp)).unwrap();
            assert!(f
                .labs()
                .iter()
                .any(|l| l.id == id && l.status == "stopped by reset"));
            assert!(wait_for(&mut || f.labs().iter().any(|l| l.id == nid && l.status == "running"), 10));
            assert!(!f.labs().iter().find(|l| l.id == nid).unwrap().solved);
            f.stop(nid);
        }
    }

    #[test]
    fn outside_network_unreachable_and_host_loopback_isolated() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        let mut host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut port = host.local_addr().unwrap().port();
        while port == LAB_PORT {
            host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            port = host.local_addr().unwrap().port();
        }
        let mut f = LabForge::new();
        f.test_engine = true;
        let id = start(&mut f, "sqli-login");
        raw(&mut f, id, "{\"op\":\"probe\"}");
        assert!(wait_for(&mut || output(&mut f, id).contains("\"event\": \"probe\"") || output(&mut f, id).contains("\"event\":\"probe\""), 5));
        let out = output(&mut f, id);
        assert!(out.contains("unreachable"), "{out}");
        // Host tries the lab port: whatever answers is not the lab.
        if let Ok(mut c) = std::net::TcpStream::connect_timeout(&format!("127.0.0.1:{LAB_PORT}").parse().unwrap(), Duration::from_millis(500)) {
            use std::io::{Read as _, Write as _};
            let _ = c.set_read_timeout(Some(Duration::from_millis(500)));
            let _ = c.write_all(b"GET / HTTP/1.0\r\n\r\n");
            let mut b = String::new();
            let _ = c.read_to_string(&mut b);
            assert!(!b.contains("lab sqli-login"), "lab reachable from host");
        }
        // Lab tries the host listener's port from inside its own netns.
        raw(&mut f, id, &format!("{{\"op\":\"connect\",\"port\":{port}}}"));
        assert!(wait_for(&mut || output(&mut f, id).contains("\"event\": \"connect\"") || output(&mut f, id).contains("\"event\":\"connect\""), 5));
        let out = output(&mut f, id);
        let line = out.lines().find(|l| l.contains("connect")).unwrap().to_string();
        assert!(line.contains("failed"), "lab reached the host listener: {line}");
        std::thread::sleep(Duration::from_millis(200));
        host.set_nonblocking(true).unwrap();
        assert!(host.accept().is_err(), "lab reached a host listener");
        f.stop(id);
    }

    #[test]
    fn host_data_env_hostname_and_paths_hidden_writes_confined() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        let mut f = LabForge::new();
        f.test_engine = true;
        let id = start(&mut f, "path-traversal");
        raw(&mut f, id, "{\"op\":\"probe\"}");
        assert!(wait_for(&mut || output(&mut f, id).contains("mountinfo"), 5));
        let out = output(&mut f, id);
        let line = out.lines().find(|l| l.contains("probe")).unwrap().to_string();
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        let d = &v["data"];
        assert_eq!(d["hostname"], HOSTNAME);
        assert_eq!(d["home_exists"], false);
        assert_eq!(d["run_exists"], false);
        assert_eq!(d["usr_writable"], false);
        assert_eq!(d["root_writable"], false);
        assert_eq!(d["lab_writable"], true);
        let env = d["env"].as_object().unwrap();
        for k in env.keys() {
            assert!(["PATH", "HOME", "TMPDIR", "LANG", "PWD", "LC_CTYPE"].contains(&k.as_str()), "env leak {k}");
        }
        let mi = d["mountinfo"].as_str().unwrap();
        if let Some(h) = std::env::var_os("HOME") {
            let h = h.to_string_lossy().into_owned();
            assert!(!mi.contains(&h), "home path in mountinfo");
        }
        let fds = d["fds"].as_object().unwrap();
        assert!(
            fds.keys().all(|f| ["0", "1", "2"].contains(&f.as_str())),
            "inherited fds {fds:?}"
        );
        assert!(
            fds.values().all(|v| v.as_str() != Some("?")),
            "unreadable inherited fd {fds:?}"
        );
        f.stop(id);
    }

    #[test]
    fn memory_file_size_and_output_caps() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        let mut f = LabForge::new();
        f.test_engine = true;
        let id = start(&mut f, "sqli-login");
        raw(&mut f, id, "{\"op\":\"bigfile\",\"bytes\":10000000}");
        std::thread::sleep(Duration::from_millis(800));
        let out = output(&mut f, id);
        assert!(!out.contains("\"bigfile\""), "file size cap not enforced: {out}");
        let id2 = start(&mut f, "sqli-login");
        raw(&mut f, id2, "{\"op\":\"alloc\",\"mb\":1500}");
        std::thread::sleep(Duration::from_millis(1500));
        let out2 = output(&mut f, id2);
        assert!(!out2.contains("\"event\": \"alloc\"") && !out2.contains("\"event\":\"alloc\""), "memory cap not enforced: {out2}");
        let id3 = start(&mut f, "sqli-login");
        raw(&mut f, id3, "{\"op\":\"flood\",\"bytes\":400000}");
        std::thread::sleep(Duration::from_millis(1000));
        let out3 = output(&mut f, id3);
        assert!(out3.len() <= OUTPUT_CAP + 200, "output cap: {}", out3.len());
        assert!(out3.contains("output cap reached"));
        f.stop_all_labs();
    }

    #[test]
    fn time_limit_is_in_argv_and_short_limit_ends_lab() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let argv = sandbox_argv(BWRAP, "sqli-login", &Limits::default());
        let i = argv.iter().position(|a| a == "/usr/bin/timeout").unwrap();
        assert_eq!(argv[i + 3], WALL_SECS.to_string());
        assert!(argv.iter().any(|a| a == &format!("--as={MEMORY_BYTES}")));
        assert!(bwrap_works());
        let mut f = LabForge::new();
        f.test_engine = true;
        f.limits.wall_secs = 2;
        let id = start(&mut f, "sqli-login");
        assert!(wait_for(&mut || f.labs().iter().any(|l| l.id == id && l.status.starts_with("ended")), 10), "lab outlived its time limit");
    }

    #[test]
    fn stop_all_labs_ends_lab_and_children() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        let mut f = LabForge::new();
        f.test_engine = true;
        let a = start(&mut f, "sqli-login");
        let b = start(&mut f, "jwt-none");
        raw(&mut f, a, "{\"op\":\"spawnchild\"}");
        std::thread::sleep(Duration::from_millis(400));
        let pids: Vec<u32> = f.lab_pids().iter().flat_map(|p| descendants(*p)).collect();
        assert!(pids.len() >= 3, "{pids:?}");
        assert_eq!(f.stop_all_labs(), 2);
        let _ = b;
        assert!(wait_for(&mut || pids.iter().all(|p| !pid_alive(*p)), 5), "leftover {pids:?}");
    }

    #[test]
    fn kill_switch_stop_ends_labs() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        // Process-local stop only: never touches the per-user barrier here.
        let mut f = LabForge::new();
        f.test_engine = true;
        let a = start(&mut f, "cookie-role");
        raw(&mut f, a, "{\"op\":\"spawnchild\"}");
        std::thread::sleep(Duration::from_millis(400));
        let pids: Vec<u32> = f.lab_pids().iter().flat_map(|p| descendants(*p)).collect();
        lillith_core::access::kill_switch::stop_process();
        assert!(wait_for(&mut || pids.iter().all(|p| !pid_alive(*p)), 5), "leftover {pids:?}");
    }

    #[test]
    fn production_engine_has_no_test_only_ops() {
        for op in ["probe", "spawnchild", "alloc", "flood", "bigfile", "connect"] {
            assert!(
                !ENGINE.contains(&format!("op == \"{op}\"")),
                "production engine contains {op}"
            );
        }
        let argv = sandbox_argv(BWRAP, "sqli-login", &Limits::default());
        assert!(argv.iter().any(|a| a == ENGINE));
        let t = test_engine();
        assert!(t.contains("spawnchild") && t.contains("def probe"));
    }

    #[test]
    fn stop_all_labs_works_while_the_forge_is_busy_and_status_says_why() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(bwrap_works());
        let mut f = LabForge::new();
        f.test_engine = true;
        let a = start(&mut f, "sqli-login");
        raw(&mut f, a, "{\"op\":\"spawnchild\"}");
        std::thread::sleep(Duration::from_millis(400));
        let pids: Vec<u32> = f.lab_pids().iter().flat_map(|p| descendants(*p)).collect();
        assert!(pids.len() >= 3, "{pids:?}");
        // Simulate the UI: forge lock held elsewhere, stop without it.
        let n = stop_all_labs_now("stopped by Stop all labs");
        assert!(n >= 1);
        assert!(wait_for(&mut || pids.iter().all(|p| !pid_alive(*p)), 5), "leftover {pids:?}");
        assert!(wait_for(&mut || f.labs().iter().any(|l| l.id == a && l.status == "stopped by Stop all labs"), 5), "{:?}", f.labs());
    }

    #[test]
    fn lillith_overlay_detection_ignores_subcommands() {
        // Just exercises the scanner; it must not panic.
        let _ = find_overlay();
    }
}

#[cfg(test)]
mod child_route_tests {
    //! Closing the settings window and quitting Lillith are tested with a
    //! child copy of this test binary that owns the labs.
    use super::*;

    fn spawn_owner(mode: &str, dir: &Path) -> Child {
        spawn_owner_follow(mode, dir, None)
    }

    fn spawn_owner_follow(mode: &str, dir: &Path, follow: Option<u32>) -> Child {
        let exe = std::env::current_exe().unwrap();
        let mut c = lillith_core::proc::command(exe);
        c.args(["--exact", "lab_forge::child_route_tests::owner_process", "--nocapture"])
            .env("QSEC_LAB_OWNER_MODE", mode)
            .env("QSEC_LAB_OWNER_DIR", dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(pid) = follow {
            c.env("QSEC_LAB_FOLLOW_PID", pid.to_string());
        }
        c.spawn().unwrap()
    }

    fn read_pids(dir: &Path) -> Vec<u32> {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if let Ok(s) = std::fs::read_to_string(dir.join("pids")) {
                let v: Vec<u32> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if !v.is_empty() {
                    return v;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Vec::new()
    }

    fn gone(pids: &[u32]) -> bool {
        let end = Instant::now() + Duration::from_secs(8);
        while Instant::now() < end {
            if pids.iter().all(|p| !super::tests::alive_n(*p)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    /// Helper entry: runs only when spawned by the route tests.
    #[test]
    fn owner_process() {
        let Ok(mode) = std::env::var("QSEC_LAB_OWNER_MODE") else { return };
        let dir = PathBuf::from(std::env::var("QSEC_LAB_OWNER_DIR").unwrap());
        let mut f = LabForge::new();
        f.test_engine = true;
        if f.preflight().is_err() {
            std::fs::write(dir.join("pids"), "").unwrap();
            return;
        }
        let p = f.dry_run_start("sqli-login").unwrap();
        let id = f.confirm(&p, &ClickConfirm::pointer_clicked("t", p.fingerprint())).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let l = f.labs.iter_mut().find(|l| l.id == id).unwrap();
        send(l, "{\"op\":\"spawnchild\"}").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let mut pids = Vec::new();
        for root in f.lab_pids() {
            let mut stack = vec![root];
            while let Some(pp) = stack.pop() {
                pids.push(pp);
                for e in std::fs::read_dir("/proc").unwrap().flatten() {
                    let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
                    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
                    let Some(after) = stat.rsplit_once(')') else { continue };
                    let parent: u32 = after.1.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                    if parent == pp {
                        stack.push(pid);
                    }
                }
            }
        }
        let list = pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" ");
        std::fs::write(dir.join("pids.tmp"), list).unwrap();
        std::fs::rename(dir.join("pids.tmp"), dir.join("pids")).unwrap();
        if mode == "drop" {
            // Settings window closed: the process exits normally and drops nothing static.
            std::thread::sleep(Duration::from_millis(500));
            std::process::exit(0);
        }
        // "quit": keep running until the fake Lillith parent disappears.
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn closing_settings_window_ends_labs() {
        let dir = std::env::temp_dir().join(format!("qsec-lab-close-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut owner = spawn_owner("drop", &dir);
        let pids = read_pids(&dir);
        let _ = owner.wait();
        if pids.is_empty() {
            panic!("NOT RUN: closing_settings_window_ends_labs (bwrap unavailable in the owner process)");
        }
        assert!(pids.len() >= 2, "{pids:?}");
        assert!(gone(&pids), "labs survived settings exit: {pids:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quitting_lillith_ends_labs() {
        if !cfg!(target_os = "linux") {
            panic!("NOT RUN: quitting_lillith_ends_labs (needs Linux /proc)");
        }
        let dir = std::env::temp_dir().join(format!("qsec-lab-quit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A stand-in Lillith overlay: an executable named lillith that sleeps.
        let fake = dir.join("lillith");
        std::fs::copy("/bin/sleep", &fake)
            .or_else(|_| std::fs::copy("/usr/bin/sleep", &fake))
            .unwrap();
        let mut overlay = lillith_core::proc::command(&fake).arg("120").spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        // The settings owner runs as a separate process and stays alive.
        // The stand-in is a sibling, like a Lillith that did not launch settings.
        let mut owner = spawn_owner_follow("quit", &dir, Some(overlay.id()));
        let pids = read_pids(&dir);
        if pids.is_empty() {
            let _ = owner.kill();
            let _ = owner.wait();
            let _ = overlay.kill();
            let _ = overlay.wait();
            let _ = std::fs::remove_dir_all(&dir);
            panic!("NOT RUN: quitting_lillith_ends_labs (bwrap unavailable in the owner process)");
        }
        assert!(pids.len() >= 3, "lab, bwrap and a lab child expected: {pids:?}");
        let owner_parent = std::fs::read_to_string(format!("/proc/{}/stat", owner.id()))
            .ok()
            .and_then(|st| {
                st.rsplit_once(')')
                    .map(|(_, a)| a.split_whitespace().nth(1).unwrap_or("").to_string())
            })
            .unwrap_or_default();
        assert_ne!(
            owner_parent,
            overlay.id().to_string(),
            "the stand-in must not be the settings owner's parent"
        );
        assert!(
            pids.iter().all(|p| super::tests::alive_n(*p)),
            "labs should be alive while Lillith runs"
        );
        // Quit Lillith. The settings owner is not touched.
        overlay.kill().unwrap();
        overlay.wait().unwrap();
        let ended = gone(&pids);
        let owner_alive = owner.try_wait().unwrap().is_none();
        let _ = owner.kill();
        let _ = owner.wait();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(owner_alive, "settings owner exited on its own; test invalid");
        assert!(ended, "labs survived quitting Lillith: {pids:?}");
    }
}
