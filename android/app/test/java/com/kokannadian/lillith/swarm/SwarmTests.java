package com.kokannadian.lillith.swarm;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** JVM tests for the Android swarm core (no device, no android.jar). */
public final class SwarmTests {
    static int passed, failed;

    static void check(boolean ok, String what) {
        if (ok) passed++;
        else {
            failed++;
            System.out.println("FAIL: " + what);
        }
    }

    static File tmp(String n) throws Exception {
        File d = Files.createTempDirectory("swarm-" + n).toFile();
        return d;
    }

    /** Scripted model: answers by prompt content; can block until cancelled. */
    static final class Fake implements SwarmEngine.Model {
        boolean loaded = true;
        String plan = "1. Draft the list\n2. Write the notes";
        Map<String, String> work = new HashMap<>();
        String defaultWork = "Here is the result.";
        volatile boolean inCall;
        volatile boolean block;
        int calls;
        final List<String> prompts = new ArrayList<>();

        public boolean loaded() {
            return loaded;
        }

        public String complete(String system, String user, int maxTokens, SwarmEngine.Cancel cancel) throws Exception {
            calls++;
            prompts.add(user);
            inCall = true;
            try {
                while (block) {
                    if (cancel.cancelled()) throw new InterruptedException("stopped");
                    Thread.sleep(20);
                }
                if (user.startsWith("Split the user's goal")) return plan;
                for (Map.Entry<String, String> e : work.entrySet()) if (user.contains("Your task: " + e.getKey())) return e.getValue();
                return defaultWork;
            } finally {
                inCall = false;
            }
        }
    }

    static final class React implements SwarmEngine.Reactions {
        final List<String> clips = new ArrayList<>();
        public void react(String c) {
            synchronized (clips) {
                clips.add(c);
            }
        }
    }

    static void waitFor(java.util.function.BooleanSupplier s, long ms) throws Exception {
        long end = System.currentTimeMillis() + ms;
        while (!s.getAsBoolean() && System.currentTimeMillis() < end) Thread.sleep(20);
    }

    static SwarmEngine start(SwarmEngine e, String goal) throws Exception {
        String err = e.askStart(goal);
        check(err == null, "askStart ok: " + err);
        check(e.confirmPending(), "confirm card shown");
        err = e.confirmStart();
        check(err == null, "confirmStart ok: " + err);
        return e;
    }

    public static void main(String[] args) throws Exception {
        planning();
        paths();
        approvals();
        denyAndTimeout();
        stopMidTask();
        auditFailClosed();
        restart();
        noModel();
        templates();
        lifespans();
        System.out.println("swarm tests: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }

    static void planning() {
        check(SwarmPlan.parsePlan("1. Alpha\n2) Beta\n- Gamma", 4).size() == 3, "numbered/bulleted plan");
        check(SwarmPlan.parsePlan("Sure! Here is a plan:\n1. Alpha\n2. Beta", 4).get(0).title.equals("Alpha"), "plan with preamble");
        check(SwarmPlan.parsePlan("[\"Alpha\", \"Beta\"]", 4).size() == 2, "json array plan");
        check(SwarmPlan.parsePlan("I cannot help with that.", 4).isEmpty(), "unparseable plan -> empty");
        check(SwarmPlan.parsePlan("1. a\n2. b\n3. c\n4. d\n5. e\n6. f", 4).size() == 4, "plan capped at 4");
        check(SwarmPlan.parsePlan("1. Same\n2. same", 4).size() == 1, "duplicate tasks dropped");
        List<SwarmPlan.Planned> f = SwarmPlan.fallbackPlan("plan trip; pack bags then book hotel", 4);
        check(f.size() == 3 && f.get(2).title.equals("book hotel"), "fallback splits on ; and then");
        check(SwarmPlan.fallbackPlan("just one thing", 4).size() == 1, "fallback whole goal");
        SwarmPlan.assign(f);
        check(f.get(0).bot.equals("Nyx") && f.get(1).bot.equals("Raven"), "round robin bots");
        SwarmOps.Parsed p = SwarmOps.parse("Result text\n=== WRITE notes.txt\nhello\n=== END\n=== DELETE old.txt");
        check(p.ops.size() == 2 && !p.ops.get(0).delete && p.ops.get(0).content.equals("hello\n") && p.ops.get(1).delete, "ops parsed");
        check(p.text.equals("Result text"), "text result kept");
        check(SwarmOps.parse("=== WRITE a.txt\nno end").ops.isEmpty(), "unclosed WRITE ignored");
    }

    static void paths() throws Exception {
        File root = SwarmPaths.projectDir(new File(tmp("paths"), "projects"), "run-1");
        Files.write(new File(root, "ok.txt").toPath(), "x".getBytes());
        File outside = tmp("outside");
        Files.createSymbolicLink(new File(root, "link").toPath(), outside.toPath());
        Files.createSymbolicLink(new File(root, "flink").toPath(), new File(outside, "f.txt").toPath());
        String[] bad = {"../x", "a/../../x", "/etc/passwd", "..", "a/..", "./a", "a//b", "a/", "~/.ssh/id", "C:\\x",
                "a\\b", "link/escape.txt", "flink", "", "a/\u0000b"};
        for (String b : bad) {
            boolean refused = false;
            try {
                SwarmPaths.resolve(root, b);
            } catch (SwarmPaths.Refused e) {
                refused = true;
            }
            check(refused, "path refused: " + b.replace("\u0000", "<nul>"));
        }
        check(SwarmPaths.resolve(root, "sub/dir/new.txt").getPath().startsWith(root.getPath()), "good nested path ok");
        check(SwarmPaths.resolve(root, "ok.txt").isFile(), "good existing path ok");
    }

    static String writeReply(String path, String content) {
        return "Done.\n=== WRITE " + path + "\n" + content + "\n=== END";
    }

    static void approvals() throws Exception {
        File root = tmp("appr");
        Fake m = new Fake();
        m.work.put("Draft the list", writeReply("list.txt", "milk"));
        m.work.put("Write the notes", writeReply("list.txt", "milk and eggs"));
        React r = new React();
        SwarmEngine e = start(new SwarmEngine(root, m, null, r), "shopping");
        waitFor(() -> e.pendingCard() != null, 5000);
        SwarmEngine.CardView c = e.pendingCard();
        check(c != null && c.kind.equals("create") && c.path.equals("list.txt") && c.content.equals("milk\n"), "card shows exact path and content");
        check(e.tasks().get(0).state == SwarmEngine.State.NEEDS_OK, "task shows needs your OK");
        check(!new File(new File(root, "projects/" + e.project()), "list.txt").exists(), "nothing written before approval");
        check(!e.answer(c.id, "wrong-binding", true), "wrong binding refused");
        check(e.pendingCard() != null, "card still open after wrong binding");
        check(e.answer(c.id, c.binding, true), "approval accepted");
        check(!e.answer(c.id, c.binding, true), "approval is single use");
        waitFor(() -> e.pendingCard() != null, 5000);
        SwarmEngine.CardView c2 = e.pendingCard();
        check(c2 != null && c2.kind.equals("overwrite") && "milk\n".equals(c2.before) && c2.content.equals("milk and eggs\n"),
                "overwrite card shows before and after");
        check(!c2.binding.equals(c.binding), "binding differs per change");
        e.answer(c2.id, c2.binding, true);
        e.awaitIdle(5000);
        File f = new File(new File(root, "projects/" + e.project()), "list.txt");
        check(new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8).equals("milk and eggs\n"), "approved writes happened");
        check(e.files().contains("list.txt"), "files view lists produced file");
        String audit = e.auditTail();
        check(audit.contains("SWARM start") && audit.contains("SWARM approved") && audit.contains("SWARM write") && audit.contains("SWARM stop"),
                "audit has start, approved, write, stop");
        check(r.clips.contains(SwarmEngine.CLIP_WORKING) && r.clips.contains(SwarmEngine.CLIP_APPROVAL) && r.clips.contains(SwarmEngine.CLIP_DONE),
                "reactions working/approval/done: " + r.clips);

        // Binding changes when the content changes.
        String b1 = SwarmApprovals.bind("n", "create", "a", "x", null);
        check(!b1.equals(SwarmApprovals.bind("n", "create", "a", "y", null)), "binding tied to content");
        check(!b1.equals(SwarmApprovals.bind("n", "create", "b", "x", null)), "binding tied to path");
        check(!b1.equals(SwarmApprovals.bind("m", "create", "a", "x", null)), "binding tied to nonce");
    }

    static void denyAndTimeout() throws Exception {
        File root = tmp("deny");
        Fake m = new Fake();
        m.work.put("Draft the list", writeReply("a.txt", "A") + "\n=== DELETE a.txt");
        SwarmEngine e = start(new SwarmEngine(root, m, null, new React()), "x");
        waitFor(() -> e.pendingCard() != null, 5000);
        SwarmEngine.CardView c = e.pendingCard();
        e.answer(c.id, c.binding, false);
        e.awaitIdle(5000);
        File dir = new File(root, "projects/" + e.project());
        check(!new File(dir, "a.txt").exists(), "denied create not written");
        check(e.auditTail().contains("SWARM refused"), "refusal audited");
        check(e.tasks().get(0).result.contains("Not done"), "denial shown in result");

        // The copied example block is dropped, and a text result is only saved by Ko's tap, once.
        check(SwarmOps.parse("=== WRITE filename.txt\n(file content)\n=== END").ops.isEmpty(), "copied example block ignored");
        SwarmEngine e5 = start(new SwarmEngine(tmp("save"), new Fake(), null, new React()), "x");
        e5.awaitIdle(5000);
        check(e5.files().isEmpty(), "text result not saved by itself");
        String saved = e5.saveResult(0);
        check(saved.startsWith("Saved result-1-") && e5.files().size() == 1, "tap saves the text result: " + saved);
        check(e5.readFile(e5.files().get(0)).contains("Here is the result."), "saved text matches");
        check(e5.saveResult(0).contains("already saved") && e5.saveResult(99).equals("Nothing to save."), "never overwrites; bad index refused");
        check(e5.auditTail().contains("saved by tap"), "tap save audited");

        // Leaving the screen = no.
        Fake m2 = new Fake();
        m2.work.put("Draft the list", writeReply("b.txt", "B"));
        SwarmEngine e2 = start(new SwarmEngine(tmp("leave"), m2, null, new React()), "x");
        waitFor(() -> e2.pendingCard() != null, 5000);
        e2.screenLeft();
        e2.awaitIdle(5000);
        check(!new File(new File(root, "x"), "b.txt").exists() && e2.tasks().get(0).result.contains("left the screen"), "leaving screen denies");

        // Timeout = no.
        Fake m3 = new Fake();
        m3.work.put("Draft the list", writeReply("c.txt", "C"));
        File r3 = tmp("timeout");
        SwarmEngine e3 = start(new SwarmEngine(r3, m3, null, new React(), 400), "x");
        e3.awaitIdle(5000);
        check(!e3.running() && !new File(new File(r3, "projects/" + e3.project()), "c.txt").exists(), "timeout denies");
        check(e3.tasks().get(0).result.contains("no answer in time"), "timeout reported");

        // Start confirm cancelled by leaving the screen.
        SwarmEngine e4 = new SwarmEngine(tmp("confirm"), new Fake(), null, new React());
        e4.askStart("goal");
        e4.screenLeft();
        check(!e4.confirmPending() && !e4.running(), "leaving before confirm does not start");
        check(e4.confirmStart() != null, "confirm after cancel does nothing");
    }

    static void stopMidTask() throws Exception {
        File root = tmp("stop");
        Fake m = new Fake();
        m.block = true;
        React r = new React();
        SwarmEngine e = start(new SwarmEngine(root, m, null, r), "a; b; c");
        waitFor(() -> m.inCall, 3000);
        long t0 = System.currentTimeMillis();
        e.stopAll();
        boolean idle = e.awaitIdle(3000);
        check(idle && System.currentTimeMillis() - t0 < 2500, "stop all ends a blocked model call promptly");
        check(e.status().equals("Stopped."), "status stopped: " + e.status());
        check(r.clips.contains(SwarmEngine.CLIP_STOPPED), "stopped reaction");

        // Stop while waiting for approval.
        Fake m2 = new Fake();
        m2.work.put("Draft the list", writeReply("s.txt", "S"));
        SwarmEngine e2 = start(new SwarmEngine(root, m2, null, new React()), "x");
        waitFor(() -> e2.pendingCard() != null, 5000);
        e2.stopAll();
        check(e2.awaitIdle(3000), "stop while waiting for OK ends run");
        check(e2.pendingCard() == null, "card closed by stop");
        check(!new File(new File(root, "projects/" + e2.project()), "s.txt").exists(), "stopped approval not written");
        boolean stopped = false;
        for (SwarmEngine.Task t : e2.tasks()) if (t.state == SwarmEngine.State.STOPPED) stopped = true;
        check(stopped, "unfinished tasks stopped");
        check(!e2.project().equals(e.project()), "each run gets a new project folder");
    }

    static void auditFailClosed() throws Exception {
        File root = tmp("audit");
        // audit.log is a directory: it can't be written.
        check(new File(root, "audit.log").mkdirs(), "make audit dir");
        Fake m = new Fake();
        SwarmEngine e = new SwarmEngine(root, m, null, new React());
        e.askStart("x");
        String err = e.confirmStart();
        check(err != null && !e.running() && m.calls == 0, "start refused when audit can't be written");

        File root2 = tmp("audit2");
        Fake m2 = new Fake();
        m2.work.put("Draft the list", writeReply("w.txt", "W"));
        SwarmEngine e2 = start(new SwarmEngine(root2, m2, null, new React()), "x");
        waitFor(() -> e2.pendingCard() != null, 5000);
        SwarmEngine.CardView c = e2.pendingCard();
        File audit = new File(root2, "audit.log");
        check(audit.delete() && audit.mkdir(), "replace audit log with a folder");
        e2.answer(c.id, c.binding, true);
        e2.awaitIdle(5000);
        check(!new File(new File(root2, "projects/" + e2.project()), "w.txt").exists(), "approved write not done when audit can't be written");
    }

    static void restart() throws Exception {
        File root = tmp("restart");
        Fake m = new Fake();
        m.work.put("Draft the list", writeReply("r.txt", "R"));
        SwarmEngine e = start(new SwarmEngine(root, m, null, new React()), "x");
        waitFor(() -> e.pendingCard() != null, 5000);
        // Simulate process death: a new engine reads the saved state.
        Fake m2 = new Fake();
        SwarmEngine e2 = new SwarmEngine(root, m2, null, new React());
        check(!e2.running() && m2.calls == 0, "restart does not resume");
        boolean allStopped = !e2.tasks().isEmpty();
        for (SwarmEngine.Task t : e2.tasks()) {
            if (t.state == SwarmEngine.State.WAITING || t.state == SwarmEngine.State.WORKING || t.state == SwarmEngine.State.NEEDS_OK) allStopped = false;
        }
        check(allStopped, "unfinished tasks show stopped after restart");
        check(e2.pendingCard() == null, "no approval card survives restart");
        e.stopAll();
        e.awaitIdle(3000);
        SwarmEngine e3 = new SwarmEngine(root, new Fake(), null, new React());
        check(e3.status().startsWith("Stopped") || e3.status().contains("finished"), "finished state kept: " + e3.status());
    }

    static void noModel() throws Exception {
        Fake m = new Fake();
        m.loaded = false;
        SwarmEngine e = new SwarmEngine(tmp("nomodel"), m, null, new React());
        String err = e.askStart("x");
        check(err != null && err.contains("No model is loaded"), "no model: plain message");
        check(!e.confirmPending() && m.calls == 0 && e.tasks().isEmpty(), "no model: nothing runs or is faked");

        // Fallback plan when the model plan can't be read.
        Fake m2 = new Fake();
        m2.plan = "hmm, not sure";
        SwarmEngine e2 = start(new SwarmEngine(tmp("fb"), m2, null, new React()), "alpha; beta");
        e2.awaitIdle(5000);
        check(e2.planSource().equals("fallback") && e2.tasks().size() == 2, "fallback plan used");
    }

    static void templates() throws Exception {
        java.io.File dir = tmp("tpl");
        List<SwarmEngine.Task> tasks = new ArrayList<>();
        SwarmEngine.Task t1 = new SwarmEngine.Task("Draft the list", "Nyx");
        t1.state = SwarmEngine.State.DONE;
        t1.result = "Created list.txt (approved)";
        tasks.add(t1);
        SwarmTemplates.Template t = SwarmTemplates.fromRun("Weekend trip", "plan a trip to {{place}}; read /home/ko/secret.txt", tasks, 1700000000000L);
        check(SwarmTemplates.ID.matcher(t.id).matches(), "template id format: " + t.id);
        check(!t.goal.contains("/home/ko"), "absolute path not stored: " + t.goal);
        check(t.slots.size() == 2, "blanks found: " + t.slots.size());
        SwarmTemplates.save(dir, t);
        String json = new String(Files.readAllBytes(new java.io.File(dir, t.id + ".json").toPath()), StandardCharsets.UTF_8);
        check(json.contains("\"format\":\"lillith-swarm-template\"") && json.contains("\"version\":1"), "format fields");
        check(!json.contains("approved") && !json.contains("list.txt") && !json.contains("binding"), "no approvals or produced files stored");
        SwarmTemplates.Listing l = SwarmTemplates.list(dir);
        check(l.templates.size() == 1 && l.notes.isEmpty(), "round trip list");
        SwarmTemplates.Template r = l.templates.get(0);
        check(r.name.equals(t.name) && r.goal.equals(t.goal) && r.tasks.size() == 1 && r.tasks.get(0).bot.equals("Nyx")
                && r.createdMs == 1700000000000L && r.slots.size() == t.slots.size(), "round trip fields");
        check(SwarmTemplates.toJson(r).equals(json), "round trip json identical");

        // blank filling, one pass, plain text
        java.util.Map<String, String> v = new java.util.HashMap<>();
        v.put("a", "{{b}} $1 \\");
        v.put("b", "B");
        check(SwarmTemplates.fill("x {{a}} {{a}} {{c}}", v).equals("x {{b}} $1 \\ {{b}} $1 \\ {{c}}"), "fill one pass: " + SwarmTemplates.fill("x {{a}} {{a}} {{c}}", v));

        // corrupt / unknown version skipped with a note
        Files.write(new java.io.File(dir, "broken.json").toPath(), "{not json".getBytes());
        Files.write(new java.io.File(dir, "future.json").toPath(),
                "{\"format\":\"lillith-swarm-template\",\"version\":2,\"id\":\"future\",\"name\":\"n\",\"goal\":\"g\"}".getBytes());
        l = SwarmTemplates.list(dir);
        check(l.templates.size() == 1 && l.notes.size() == 1 && l.notes.get(0).startsWith("2 template files"), "corrupt and unknown version skipped: " + l.notes);

        // rename / delete
        SwarmTemplates.rename(dir, r, "New name");
        check(SwarmTemplates.list(dir).templates.get(0).name.equals("New name"), "rename");
        check(SwarmTemplates.delete(dir, r.id) && SwarmTemplates.list(dir).templates.isEmpty(), "delete");
        check(!SwarmTemplates.delete(dir, "../x"), "delete refuses bad id");

        // starters
        List<SwarmTemplates.Template> st = SwarmTemplates.starters();
        check(st.size() == 4, "4 starters");
        for (SwarmTemplates.Template s : st) {
            SwarmTemplates.Template back = SwarmTemplates.fromJson(SwarmTemplates.toJson(s));
            check(back.id.equals(s.id) && !s.tasks.isEmpty() && s.tasks.size() <= SwarmPlan.MAX_TASKS, "starter valid " + s.id);
            for (SwarmTemplates.Task k : s.tasks) for (String b : SwarmTemplates.blanksIn(k.title)) {
                boolean has = false;
                for (SwarmTemplates.Slot sl : s.slots) if (sl.key.equals(b)) has = true;
                check(has, "starter blank has slot " + b);
            }
        }

        // run again: new folder each run, fresh approvals, template start uses template tasks
        java.io.File root = tmp("tplrun");
        Fake m = new Fake();
        m.defaultWork = writeReply("out.txt", "hi");
        SwarmEngine e = new SwarmEngine(root, m, null, new React());
        SwarmTemplates.Template s = st.get(0);
        java.util.Map<String, String> vals = new java.util.HashMap<>();
        vals.put("topic", "moving house");
        String g = SwarmTemplates.fill(s.goal, vals);
        List<String[]> preset = SwarmTemplates.filledTasks(s, vals);
        check(g.equals("Make a checklist for moving house"), "starter goal filled");
        e.askStart(g, preset);
        check(e.confirmTasks() != null && e.confirmTasks().get(0)[0].equals("List the main steps for moving house"), "confirm shows template tasks");
        e.confirmStart();
        waitFor(() -> e.pendingCard() != null, 5000);
        check(e.pendingCard() != null, "template run asks approval");
        check(e.planSource().equals("template") && e.tasks().size() == 2 && e.tasks().get(1).bot.equals("Raven"), "template tasks and bots used");
        SwarmEngine.CardView c = e.pendingCard();
        e.answer(c.id, c.binding, true);
        waitFor(() -> e.pendingCard() != null, 5000);
        if (e.pendingCard() != null) { SwarmEngine.CardView c2 = e.pendingCard(); e.answer(c2.id, c2.binding, true); }
        e.awaitIdle(5000);
        String p1 = e.project();
        boolean planned = false;
        for (String q : m.prompts) if (q.startsWith("Split the user's goal")) planned = true;
        check(!planned, "template run does not re-plan");

        e.askStart(g, preset);
        e.confirmStart();
        waitFor(() -> e.pendingCard() != null, 5000);
        SwarmEngine.CardView c3 = e.pendingCard();
        check(c3 != null && c3.kind.equals("create"), "second run asks a fresh approval (no approval carried over)");
        check(!e.project().equals(p1), "second run uses a new folder");
        e.stopAll();
        e.awaitIdle(3000);
        check(!new java.io.File(new java.io.File(root, "projects/" + e.project()), "out.txt").exists(), "stopped second run wrote nothing");
    }

    static void lifespans() throws Exception {
        // Default and clamp.
        SwarmEngine d = new SwarmEngine(tmp("life-def"), new Fake(), null, new React());
        check(d.lifeLimitMs() == SwarmEngine.DEFAULT_LIFE_MS, "default lifespan 30 min");
        d.setLifeLimitMs(10L * 60 * 60 * 1000);
        check(d.lifeLimitMs() == SwarmEngine.MAX_LIFE_MS, "lifespan capped at 4 h");

        // A blocked model call ends when the lifespan runs out, through the stop path.
        Fake m = new Fake();
        m.block = true;
        SwarmEngine e = new SwarmEngine(tmp("life-block"), m, null, new React());
        e.setLifeLimitMs(300);
        start(e, "a; b");
        waitFor(() -> m.inCall, 3000);
        check(e.awaitIdle(4000), "lifespan ends a blocked model call");
        check(e.timedOut() && e.status().startsWith("Timed out"), "status says timed out: " + e.status());
        check(e.logText().contains("Timed out"), "log says timed out");
        check(e.auditTail().contains("SWARM timeout"), "timeout audited");

        // Waiting on an approval counts: the card is dropped when the lifespan runs out.
        Fake m2 = new Fake();
        m2.work.put("Draft the list", writeReply("s.txt", "S"));
        File root = tmp("life-card");
        SwarmEngine e2 = new SwarmEngine(root, m2, null, new React());
        e2.setLifeLimitMs(600);
        start(e2, "x");
        waitFor(() -> e2.pendingCard() != null, 5000);
        check(e2.pendingCard() != null, "card open before lifespan ends");
        check(e2.awaitIdle(4000), "lifespan ends a run waiting for OK");
        check(e2.pendingCard() == null, "waiting card dropped on timeout");
        check(e2.timedOut(), "timed out while waiting for OK");
        check(!new File(new File(root, "projects/" + e2.project()), "s.txt").exists(), "timed-out approval not written");

        // A fake clock: nothing expires until the clock passes the deadline.
        Fake m3 = new Fake();
        m3.block = true;
        SwarmEngine e3 = new SwarmEngine(tmp("life-clock"), m3, null, new React());
        java.util.concurrent.atomic.AtomicLong now = new java.util.concurrent.atomic.AtomicLong(1_000_000);
        e3.setClock(now::get);
        e3.setLifeLimitMs(60_000);
        start(e3, "a");
        waitFor(() -> m3.inCall, 3000);
        Thread.sleep(300);
        check(e3.running() && !e3.timedOut(), "fake clock not advanced: still running");
        now.addAndGet(60_001);
        check(e3.awaitIdle(4000) && e3.timedOut(), "fake clock past deadline: timed out");
    }
}
