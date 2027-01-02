package com.kokannadian.lillith.swarm;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.List;

/**
 * Lillith's small local bot swarm on Android (first version). One run at a time:
 * <ol>
 * <li>Ko types a goal and taps Start, then confirms on a card (starting needs his tap).</li>
 * <li>The loaded model splits the goal into at most {@link SwarmPlan#MAX_TASKS} tasks; if its reply
 * can't be read, the goal is split deterministically.</li>
 * <li>Named bots ({@link SwarmPlan#BOTS}) work the tasks one after another, one model request at a
 * time, stepping aside while chat uses the model.</li>
 * <li>Every file create, overwrite or delete a bot asks for waits on an approval card showing the
 * exact path and content; only Ko's tap on that card, for that exact content, once, does it.</li>
 * </ol>
 * Bots only touch their run's folder under {@code swarm/projects/}. No commands, no network.
 * Every start, approval, refusal, write, delete and stop is written to the audit log first; if that
 * fails the action does not happen.
 */
public final class SwarmEngine {
    /** The model, as the swarm sees it. Implemented by the Android glue around the loaded GGUF. */
    public interface Model {
        /** True when a model is loaded in memory right now. */
        boolean loaded();
        /** Blocking; returns the reply text. Should stop early when {@code cancel} is set. */
        String complete(String system, String user, int maxTokens, Cancel cancel) throws Exception;
    }

    public interface Cancel {
        boolean cancelled();
    }

    /** Chat's hold on the model: swarm requests wait while chat is busy. */
    public interface ChatGate {
        boolean chatBusy();
    }

    /** Avatar reactions (clip names that exist in the pack). */
    public interface Reactions {
        void react(String clip);
    }

    public interface Listener {
        void changed();
    }

    public static final String CLIP_WORKING = "event_loading";
    public static final String CLIP_APPROVAL = "event_approval_needed";
    public static final String CLIP_DONE = "victory_jump";
    public static final String CLIP_STOPPED = "pose_shush";
    public static final String CLIP_FAILED = "event_error";

    static final int PLAN_TOKENS = 120;
    static final int WORK_TOKENS = 320;
    static final int MAX_GOAL = 600;
    static final long APPROVAL_TIMEOUT_MS = 5 * 60 * 1000L;
    static final int MAX_LOG = 300;
    /** Default lifespan of one swarm run and of each bot task: 30 minutes. */
    public static final long DEFAULT_LIFE_MS = 30 * 60 * 1000L;
    /** Hard upper bound on the lifespan: 4 hours. */
    public static final long MAX_LIFE_MS = 4 * 60 * 60 * 1000L;
    /** Shortest lifespan the screen accepts (tests may set less). */
    public static final long MIN_LIFE_MS = 60 * 1000L;

    public enum State { WAITING, WORKING, NEEDS_OK, DONE, FAILED, STOPPED }

    public static final class Task {
        public final String title;
        public final String bot;
        public volatile State state = State.WAITING;
        public volatile String result = "";
        Task(String title, String bot) {
            this.title = title;
            this.bot = bot;
        }
    }

    /** Immutable view for the screen. */
    public static final class CardView {
        public final String id, binding, kind, path, content, before, project;
        public final long expiresAt;
        CardView(SwarmApprovals.Card c, String project) {
            id = c.id;
            binding = c.binding;
            kind = c.kind;
            path = c.path;
            content = c.content;
            before = c.before;
            expiresAt = c.expiresAt;
            this.project = project;
        }
    }

    private final File root; // <files>/swarm
    private final File projects;
    private final SwarmAudit audit;
    private final Model model;
    private final ChatGate chat;
    private final Reactions reactions;
    private final SwarmApprovals approvals;

    private final List<Task> tasks = new ArrayList<>();
    private final List<String> log = new ArrayList<>();
    private final List<Listener> listeners = new ArrayList<>();

    private String goal = "";
    private String project = "";
    private File projectDir;
    private volatile boolean running;
    private volatile boolean stopAsked;
    /** The running run / task was stopped because its lifespan ran out. */
    private volatile boolean timedOut;
    private volatile long lifeMs = DEFAULT_LIFE_MS;
    private volatile long runDeadline;
    private volatile long taskDeadline;
    private Thread watchdog;
    /** Clock for lifespans (tests inject one). */
    interface Clock { long now(); }
    private Clock clock = System::currentTimeMillis;
    private volatile boolean planning;
    private String planSource = "";
    private String status = "Idle";
    private boolean confirmPending;
    private String confirmGoal = "";
    private List<String[]> confirmTasks; // from a template run: title, bot (already filled)
    private Thread worker;
    private volatile SwarmApprovals.Answer lastAnswer;
    private volatile String lastAnswerId;
    private int runCounter;
    /** Template tasks to use instead of planning (set before confirm). */
    private List<String[]> presetTasks;

    public SwarmEngine(File swarmRoot, Model model, ChatGate chat, Reactions reactions) {
        this(swarmRoot, model, chat, reactions, APPROVAL_TIMEOUT_MS);
    }

    SwarmEngine(File swarmRoot, Model model, ChatGate chat, Reactions reactions, long approvalTimeoutMs) {
        this.root = swarmRoot;
        this.projects = new File(swarmRoot, "projects");
        this.audit = new SwarmAudit(new File(swarmRoot, "audit.log"));
        this.model = model;
        this.chat = chat;
        this.reactions = reactions;
        this.approvals = new SwarmApprovals(approvalTimeoutMs);
        restore();
    }

    public File root() {
        return root;
    }

    public void addListener(Listener l) {
        synchronized (this) {
            listeners.add(l);
        }
    }

    public void removeListener(Listener l) {
        synchronized (this) {
            listeners.remove(l);
        }
    }

    private void fire() {
        List<Listener> ls;
        synchronized (this) {
            ls = new ArrayList<>(listeners);
        }
        for (Listener l : ls) {
            try {
                l.changed();
            } catch (RuntimeException ignored) {
            }
        }
    }

    private void react(String clip) {
        if (reactions != null) {
            try {
                reactions.react(clip);
            } catch (RuntimeException ignored) {
            }
        }
    }

    private synchronized void addLog(String s) {
        log.add(s);
        while (log.size() > MAX_LOG) log.remove(0);
    }

    // ---------- state after process death ----------

    private void restore() {
        File f = new File(root, "state.txt");
        if (!f.isFile()) return;
        try {
            List<String> lines = Files.readAllLines(f.toPath(), StandardCharsets.UTF_8);
            if (lines.isEmpty() || !lines.get(0).equals("lillith-swarm-state 1")) return;
            boolean wasRunning = false;
            for (String l : lines) {
                String[] p = l.split("\t", -1);
                if (p[0].equals("goal") && p.length > 1) goal = unesc(p[1]);
                else if (p[0].equals("project") && p.length > 1) project = unesc(p[1]);
                else if (p[0].equals("running") && p.length > 1) wasRunning = p[1].equals("1");
                else if (p[0].equals("plan") && p.length > 1) planSource = unesc(p[1]);
                else if (p[0].equals("task") && p.length > 4) {
                    Task t = new Task(unesc(p[2]), unesc(p[1]));
                    try {
                        t.state = State.valueOf(p[3]);
                    } catch (IllegalArgumentException e) {
                        t.state = State.STOPPED;
                    }
                    t.result = unesc(p[4]);
                    tasks.add(t);
                }
            }
            if (!project.isEmpty()) {
                File d = new File(projects, project);
                if (d.isDirectory()) projectDir = d;
            }
            if (wasRunning) {
                // Process died mid-run: unfinished tasks show as stopped and nothing restarts.
                for (Task t : tasks) {
                    if (t.state == State.WAITING || t.state == State.WORKING || t.state == State.NEEDS_OK) {
                        t.state = State.STOPPED;
                        if (t.result.isEmpty()) t.result = "Stopped: the app closed before this task finished.";
                    }
                }
                status = "Stopped: the app closed during the last run.";
                addLog(status);
                audit.log("restart", "unfinished tasks marked stopped");
            } else {
                status = tasks.isEmpty() ? "Idle" : "Last run finished.";
            }
            save();
        } catch (IOException | RuntimeException e) {
            tasks.clear();
            status = "Idle";
        }
    }

    private synchronized void save() {
        StringBuilder sb = new StringBuilder("lillith-swarm-state 1\n");
        sb.append("goal\t").append(esc(goal)).append('\n');
        sb.append("project\t").append(esc(project)).append('\n');
        sb.append("running\t").append(running ? "1" : "0").append('\n');
        sb.append("plan\t").append(esc(planSource)).append('\n');
        for (Task t : tasks) {
            sb.append("task\t").append(esc(t.bot)).append('\t').append(esc(t.title)).append('\t')
                    .append(t.state.name()).append('\t').append(esc(t.result)).append('\n');
        }
        try {
            atomicWrite(new File(root, "state.txt"), sb.toString().getBytes(StandardCharsets.UTF_8));
        } catch (IOException ignored) {
            // State is a convenience; losing it only means the board starts empty next time.
        }
    }

    static void atomicWrite(File f, byte[] data) throws IOException {
        File dir = f.getParentFile();
        if (dir != null && !dir.isDirectory() && !dir.mkdirs()) throw new IOException("can't make " + dir);
        File tmp = new File(dir, f.getName() + ".tmp");
        try (FileOutputStream out = new FileOutputStream(tmp)) {
            out.write(data);
            out.flush();
            out.getFD().sync();
        }
        try {
            Files.move(tmp.toPath(), f.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
        } catch (IOException e) {
            Files.move(tmp.toPath(), f.toPath(), StandardCopyOption.REPLACE_EXISTING);
        }
    }

    static String esc(String s) {
        if (s == null) return "";
        return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "");
    }

    static String unesc(String s) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '\\' && i + 1 < s.length()) {
                char n = s.charAt(++i);
                sb.append(n == 't' ? '\t' : n == 'n' ? '\n' : n);
            } else sb.append(c);
        }
        return sb.toString();
    }

    // ---------- start ----------

    /** Step 1: Ko taps Start. Shows the confirm card; nothing runs yet. Returns an error or null. */
    public synchronized String askStart(String g) {
        return askStart(g, null);
    }

    synchronized String askStart(String g, List<String[]> preset) {
        if (running) return "The swarm is already working. Stop it first.";
        String s = g == null ? "" : g.trim();
        if (s.isEmpty()) return "Type a goal first.";
        if (s.length() > MAX_GOAL) return "That goal is too long (max " + MAX_GOAL + " characters).";
        if (model == null || !model.loaded()) {
            status = "No model is loaded, so the swarm can't work. Open chat or Setup and load her model first.";
            addLog(status);
            fire();
            return status;
        }
        confirmPending = true;
        confirmGoal = s;
        confirmTasks = preset;
        fire();
        return null;
    }

    public synchronized boolean confirmPending() {
        return confirmPending;
    }

    public synchronized String confirmGoal() {
        return confirmGoal;
    }

    public synchronized List<String[]> confirmTasks() {
        return confirmTasks == null ? null : new ArrayList<>(confirmTasks);
    }

    /** Step 2: Ko taps "Start the swarm" on the confirm card. Returns an error or null. */
    public synchronized String confirmStart() {
        if (!confirmPending) return "Nothing to start.";
        confirmPending = false;
        if (running) return "The swarm is already working.";
        if (model == null || !model.loaded()) {
            status = "No model is loaded, so the swarm can't work. Open chat or Setup and load her model first.";
            addLog(status);
            fire();
            return status;
        }
        if (!audit.log("start", "goal: " + confirmGoal)) {
            status = "Couldn't write the audit log, so the swarm did not start.";
            addLog(status);
            fire();
            return status;
        }
        goal = confirmGoal;
        presetTasks = confirmTasks;
        confirmTasks = null;
        // New project folder for every run.
        runCounter++;
        String name = "run-" + System.currentTimeMillis() + "-" + runCounter;
        try {
            projectDir = SwarmPaths.projectDir(projects, name);
        } catch (SwarmPaths.Refused e) {
            status = "Couldn't make the project folder: " + e.getMessage();
            addLog(status);
            fire();
            return status;
        }
        project = name;
        tasks.clear();
        planSource = "";
        stopAsked = false;
        timedOut = false;
        runDeadline = clock.now() + lifeMs;
        taskDeadline = 0;
        running = true;
        planning = true;
        status = "Planning...";
        addLog("Started: " + goal + " (folder " + project + ")");
        save();
        worker = new Thread(this::run, "lillith-swarm");
        worker.setDaemon(true);
        worker.start();
        startWatchdog();
        addLog("Time limit: " + Math.max(1, lifeMs / 1000) + " s per run and per bot task (waiting for your OK counts).");
        fire();
        return null;
    }

    /** Ko taps Cancel on the confirm card, or leaves the screen before confirming. */
    public synchronized void cancelStart() {
        if (!confirmPending) return;
        confirmPending = false;
        confirmTasks = null;
        audit.log("start-cancelled", "goal: " + confirmGoal);
        addLog("Start cancelled.");
        fire();
    }

    // ---------- lifespans ----------

    /** Sets the lifespan of one run and of each bot task (clamped to 1 ms..{@link #MAX_LIFE_MS}). */
    public synchronized void setLifeLimitMs(long ms) {
        lifeMs = ms <= 0 ? DEFAULT_LIFE_MS : Math.min(ms, MAX_LIFE_MS);
    }

    public long lifeLimitMs() {
        return lifeMs;
    }

    public boolean timedOut() {
        return timedOut;
    }

    void setClock(Clock c) {
        clock = c;
    }

    private void startWatchdog() {
        Thread t = new Thread(() -> {
            while (running) {
                long now = clock.now();
                boolean runOut = now >= runDeadline;
                boolean taskOut = taskDeadline > 0 && now >= taskDeadline;
                if (runOut || taskOut) {
                    synchronized (this) {
                        if (!running || stopAsked) return;
                        timedOut = true;
                    }
                    // Same path as Stop all: model call cancelled, worker interrupted, cards closed.
                    stopAll();
                    addLog("Timed out: the " + (runOut ? "run" : "bot task") + " reached its "
                            + Math.max(1, lifeMs / 1000) + " s time limit. Bots stopped and waiting approvals were dropped.");
                    audit.log("timeout", runOut ? "run lifespan ran out" : "bot task lifespan ran out");
                    fire();
                    return;
                }
                try {
                    Thread.sleep(25);
                } catch (InterruptedException e) {
                    return;
                }
            }
        }, "lillith-swarm-lifespan");
        t.setDaemon(true);
        watchdog = t;
        t.start();
    }

    // ---------- stop / leaving ----------

    /** Stop all: cancels the model call in progress, queued tasks and any open approval card. */
    public void stopAll() {
        Thread w;
        synchronized (this) {
            confirmPending = false;
            if (!running) return;
            stopAsked = true;
            approvals.closeAll();
            w = worker;
            notifyAll();
        }
        if (modelCancel != null) modelCancel.run();
        if (w != null) w.interrupt();
        addLog("Stop all requested.");
        fire();
    }

    /** Set by the Android glue: cancels the swarm's own model call (never chat's). */
    volatile Runnable modelCancel;

    /** Gets each swarm bot's model reply, so device-action proposals in it can be offered for approval. */
    public interface ProposalSink {
        void swarmReply(String bot, String reply);
        /** True while device access is on (and not stopped), so bots may be told the proposal format. */
        default boolean proposalsOn() { return false; }
    }

    private volatile ProposalSink proposalSink;

    public void setProposalSink(ProposalSink s) {
        proposalSink = s;
    }

    /** Proposal format for bots, only when a sink is set. */
    private String proposalNote() {
        ProposalSink s = proposalSink;
        if (s == null) return "";
        try {
            if (!s.proposalsOn()) return "";
        } catch (RuntimeException e) {
            return "";
        }
        return "\n\n" + ActionProposals.instructions();
    }

    private void offerProposals(String bot, String reply) {
        ProposalSink s = proposalSink;
        if (s == null || reply == null || stopAsked) return;
        try {
            s.swarmReply(bot, reply);
        } catch (RuntimeException ignored) {
        }
    }

    public void setModelCancel(Runnable r) {
        modelCancel = r;
    }

    /** The screen was left or the app went to the background: open cards count as no. */
    public void screenLeft() {
        synchronized (this) {
            if (confirmPending) {
                confirmPending = false;
                confirmTasks = null;
                addLog("Start cancelled: the screen was left.");
            }
            SwarmApprovals.Card c = approvals.pending();
            if (c != null) {
                approvals.close(c.id, SwarmApprovals.Answer.DENIED);
                lastAnswer = SwarmApprovals.Answer.DENIED;
                lastAnswerId = c.id;
                leftScreenCard = true;
                notifyAll();
            }
        }
        fire();
    }

    private boolean leftScreenCard;

    // ---------- approvals ----------

    public synchronized CardView pendingCard() {
        SwarmApprovals.Card c = approvals.pending();
        return c == null ? null : new CardView(c, project);
    }

    /** Ko's tap on Allow (yes=true) or Deny on the card with this id and binding. */
    public boolean answer(String id, String binding, boolean yes) {
        synchronized (this) {
            SwarmApprovals.Answer a = approvals.answer(id, binding, yes, System.currentTimeMillis());
            if (a == SwarmApprovals.Answer.UNKNOWN) return false;
            lastAnswer = a;
            lastAnswerId = id;
            notifyAll();
        }
        fire();
        return true;
    }

    // ---------- views ----------

    public synchronized List<Task> tasks() {
        List<Task> out = new ArrayList<>();
        for (Task t : tasks) {
            Task c = new Task(t.title, t.bot);
            c.state = t.state;
            c.result = t.result;
            out.add(c);
        }
        return out;
    }

    public synchronized String status() {
        return status;
    }

    public synchronized String goal() {
        return goal;
    }

    public synchronized String project() {
        return project;
    }

    public synchronized String planSource() {
        return planSource;
    }

    public synchronized boolean running() {
        return running;
    }

    public synchronized String logText() {
        StringBuilder sb = new StringBuilder();
        for (String s : log) sb.append(s).append('\n');
        return sb.toString();
    }

    public String auditTail() {
        return audit.tail(6000);
    }

    /** Files in the current run's folder (relative paths), sorted. */
    public synchronized List<String> files() {
        List<String> out = new ArrayList<>();
        if (projectDir != null) list(projectDir, projectDir, out, 0);
        java.util.Collections.sort(out);
        return out;
    }

    private void list(File rootDir, File d, List<String> out, int depth) {
        File[] fs = d.listFiles();
        if (fs == null || depth > 8 || out.size() > 500) return;
        for (File f : fs) {
            if (Files.isSymbolicLink(f.toPath())) continue;
            if (f.isDirectory()) list(rootDir, f, out, depth + 1);
            else out.add(SwarmPaths.relative(rootDir, f));
        }
    }

    /** Content of a produced file (for viewing), or a message. */
    public synchronized String readFile(String rel) {
        if (projectDir == null) return "";
        try {
            File f = SwarmPaths.resolve(projectDir, rel);
            if (!f.isFile()) return "(not a file)";
            byte[] b = Files.readAllBytes(f.toPath());
            if (b.length > 64 * 1024) return "(file too big to show)";
            return new String(b, StandardCharsets.UTF_8);
        } catch (SwarmPaths.Refused e) {
            return "(refused: " + e.getMessage() + ")";
        } catch (IOException e) {
            return "(can't read: " + e.getMessage() + ")";
        }
    }

    /** File name offered for saving a task's text result. */
    static String resultFileName(int index, String title) {
        String s = title == null ? "" : title.toLowerCase(java.util.Locale.ROOT).replaceAll("[^a-z0-9]+", "-").replaceAll("^-+|-+$", "");
        if (s.length() > 40) s = s.substring(0, 40).replaceAll("-+$", "");
        return "result-" + (index + 1) + (s.isEmpty() ? "" : "-" + s) + ".txt";
    }

    /**
     * Ko taps "Save as file" under a finished task whose text is on screen: that tap is the approval.
     * Only makes a new file in the run's folder, never overwrites, and is audited first.
     */
    public synchronized String saveResult(int index) {
        if (running) return "Wait until the swarm is finished.";
        if (projectDir == null || index < 0 || index >= tasks.size()) return "Nothing to save.";
        Task t = tasks.get(index);
        if (t.state != State.DONE || t.result.trim().isEmpty()) return "Nothing to save.";
        String rel = resultFileName(index, t.title);
        try {
            File f = SwarmPaths.resolve(projectDir, rel);
            if (Files.exists(f.toPath(), LinkOption.NOFOLLOW_LINKS)) return rel + " is already saved.";
            byte[] b = (t.result + "\n").getBytes(StandardCharsets.UTF_8);
            if (!audit.log("write", "create " + rel + " (" + b.length + " bytes, saved by tap)")) {
                return "The audit log couldn't be written, so nothing was saved.";
            }
            atomicWrite(f, b);
            addLog("Saved " + rel);
            return "Saved " + rel;
        } catch (SwarmPaths.Refused | IOException e) {
            return "Couldn't save: " + e.getMessage();
        }
    }

    synchronized File projectDir() {
        return projectDir;
    }

    /** For tests: waits until the run ends. */
    boolean awaitIdle(long ms) throws InterruptedException {
        Thread w;
        synchronized (this) {
            w = worker;
        }
        if (w != null) w.join(ms);
        synchronized (this) {
            return !running;
        }
    }

    // ---------- the run ----------

    private final Cancel cancel = () -> stopAsked || Thread.currentThread().isInterrupted();

    private void run() {
        String end = "done";
        try {
            List<String[]> preset;
            synchronized (this) {
                preset = presetTasks;
                presetTasks = null;
            }
            List<SwarmPlan.Planned> plan = new ArrayList<>();
            if (preset != null && !preset.isEmpty()) {
                for (String[] p : preset) {
                    SwarmPlan.Planned pl = new SwarmPlan.Planned(p[0]);
                    pl.bot = p.length > 1 ? p[1] : null;
                    plan.add(pl);
                }
                if (plan.size() > SwarmPlan.MAX_TASKS) plan = new ArrayList<>(plan.subList(0, SwarmPlan.MAX_TASKS));
                synchronized (this) {
                    planSource = "template";
                }
            } else {
                String reply = null;
                try {
                    reply = ask("You plan tasks for a small team of helper bots.", SwarmPlan.planPrompt(goal), PLAN_TOKENS);
                } catch (Stopped s) {
                    throw s;
                } catch (Exception e) {
                    addLog("Planning failed: " + e.getMessage());
                }
                if (stopAsked) throw new Stopped();
                plan = SwarmPlan.parsePlan(reply, SwarmPlan.MAX_TASKS);
                synchronized (this) {
                    if (plan.isEmpty()) {
                        plan = SwarmPlan.fallbackPlan(goal, SwarmPlan.MAX_TASKS);
                        planSource = "fallback";
                    } else planSource = "model";
                }
                if (planSource.equals("fallback")) addLog("The model's plan couldn't be read; split the goal simply instead.");
            }
            // Keep template bot names only when they are known bots; otherwise round robin.
            boolean allNamed = true;
            for (SwarmPlan.Planned p : plan) {
                boolean known = false;
                for (String b : SwarmPlan.BOTS) if (b.equals(p.bot)) known = true;
                if (!known) allNamed = false;
            }
            if (!allNamed) SwarmPlan.assign(plan);
            synchronized (this) {
                for (SwarmPlan.Planned p : plan) tasks.add(new Task(p.title, p.bot));
                planning = false;
                status = "Working: " + tasks.size() + " task" + (tasks.size() == 1 ? "" : "s") + " (" + planSource + " plan)";
                addLog(status);
                save();
            }
            fire();
            react(CLIP_WORKING);

            for (int i = 0; i < tasks.size(); i++) {
                if (stopAsked) throw new Stopped();
                Task t = tasks.get(i);
                taskDeadline = clock.now() + lifeMs;
                t.state = State.WORKING;
                synchronized (this) {
                    status = t.bot + " is working on: " + t.title;
                    addLog(status);
                    save();
                }
                fire();
                String reply;
                try {
                    reply = ask("You are " + t.bot + ", one of Lillith's helper bots. You write plain text files.",
                            SwarmOps.workPrompt(goal, t.bot, t.title) + proposalNote(), WORK_TOKENS);
                } catch (Stopped s) {
                    throw s;
                } catch (Exception e) {
                    t.state = State.FAILED;
                    t.result = "The model failed: " + e.getMessage();
                    addLog(t.bot + " failed: " + e.getMessage());
                    save();
                    fire();
                    continue;
                }
                if (stopAsked) throw new Stopped();
                if (reply == null || reply.trim().isEmpty()) {
                    t.state = State.FAILED;
                    t.result = "The model gave no answer.";
                    addLog(t.bot + ": no answer.");
                    save();
                    fire();
                    continue;
                }
                offerProposals(t.bot, reply);
                SwarmOps.Parsed parsed = SwarmOps.parse(reply);
                // Proposal blocks are not shown on the task board.
                StringBuilder res = new StringBuilder(ProposalDisplay.visible(parsed.text, false));
                for (String n : parsed.notes) addLog(t.bot + ": " + n);
                boolean anyDenied = false;
                for (SwarmOps.Op op : parsed.ops) {
                    if (stopAsked) throw new Stopped();
                    String outcome = handleOp(t, op);
                    res.append(res.length() > 0 ? "\n" : "").append(outcome);
                    if (outcome.startsWith("Not done")) anyDenied = true;
                }
                t.result = res.toString();
                t.state = State.DONE;
                addLog(t.bot + " finished: " + t.title + (anyDenied ? " (some file changes were not approved)" : ""));
                save();
                fire();
                react(CLIP_WORKING);
            }
        } catch (Stopped s) {
            end = "stopped";
        } catch (Throwable e) {
            end = "failed";
            addLog("Swarm error: " + e);
        }
        finish(end);
    }

    private static final class Stopped extends Exception {}

    /** One model request, after waiting while chat uses the model. */
    private String ask(String system, String user, int maxTokens) throws Exception {
        boolean told = false;
        while (chat != null && chat.chatBusy()) {
            if (stopAsked) throw new Stopped();
            if (!told) {
                addLog("Waiting: chat is using the model.");
                told = true;
                fire();
            }
            Thread.sleep(250);
        }
        if (stopAsked) throw new Stopped();
        modelBusy = true;
        try {
            String r = model.complete(system, user, maxTokens, cancel);
            if (stopAsked) throw new Stopped();
            return r;
        } finally {
            modelBusy = false;
        }
    }

    volatile boolean modelBusy;

    private String handleOp(Task t, SwarmOps.Op op) throws Stopped {
        File target;
        String rel;
        try {
            target = SwarmPaths.resolve(projectDir, op.path);
            rel = SwarmPaths.relative(projectDir, target);
        } catch (SwarmPaths.Refused e) {
            audit.log("refused-path", t.bot + " " + (op.delete ? "delete " : "write ") + e.getMessage());
            addLog(t.bot + ": refused path: " + e.getMessage());
            return "Not done: refused path (" + e.getMessage() + ")";
        }
        boolean exists = Files.exists(target.toPath(), LinkOption.NOFOLLOW_LINKS);
        if (exists && !Files.isRegularFile(target.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            addLog(t.bot + ": " + rel + " is not a regular file; refused.");
            return "Not done: " + rel + " is not a regular file";
        }
        if (op.delete && !exists) return "Not done: " + rel + " doesn't exist";
        String before = null;
        if (exists) {
            try {
                byte[] b = Files.readAllBytes(target.toPath());
                if (b.length > 256 * 1024) return "Not done: " + rel + " is too big to show for approval";
                before = new String(b, StandardCharsets.UTF_8);
            } catch (IOException e) {
                return "Not done: can't read " + rel;
            }
        }
        String kind = op.delete ? "delete" : exists ? "overwrite" : "create";
        SwarmApprovals.Card card;
        synchronized (this) {
            card = approvals.open(kind, rel, op.delete ? before : op.content, op.delete ? before : before,
                    System.currentTimeMillis());
            // For delete, content shown is the file's content (stored in "content").
            t.state = State.NEEDS_OK;
            status = "Needs your OK: " + kind + " " + rel;
            addLog(t.bot + " asks to " + kind + " " + rel);
            lastAnswer = null;
            lastAnswerId = null;
            leftScreenCard = false;
            save();
        }
        fire();
        react(CLIP_APPROVAL);

        SwarmApprovals.Answer a;
        synchronized (this) {
            while (lastAnswer == null || !card.id.equals(lastAnswerId)) {
                if (stopAsked) {
                    approvals.close(card.id, SwarmApprovals.Answer.STOPPED);
                    a = SwarmApprovals.Answer.STOPPED;
                    break;
                }
                long left = card.expiresAt - System.currentTimeMillis();
                if (left <= 0) {
                    approvals.close(card.id, SwarmApprovals.Answer.TIMEOUT);
                    a = SwarmApprovals.Answer.TIMEOUT;
                    break;
                }
                try {
                    wait(Math.min(left, 500));
                } catch (InterruptedException e) {
                    // stopAll interrupts; loop checks stopAsked
                }
            }
            a = lastAnswer != null && card.id.equals(lastAnswerId) ? lastAnswer : (stopAsked ? SwarmApprovals.Answer.STOPPED : SwarmApprovals.Answer.TIMEOUT);
            if (stopAsked && a == SwarmApprovals.Answer.APPROVED) a = SwarmApprovals.Answer.STOPPED;
            t.state = State.WORKING;
        }
        if (a != SwarmApprovals.Answer.APPROVED) {
            String why = a == SwarmApprovals.Answer.TIMEOUT ? "no answer in time"
                    : a == SwarmApprovals.Answer.STOPPED ? "stopped"
                    : leftScreenCard ? "you left the screen" : "you said no";
            audit.log("refused", kind + " " + rel + " (" + why + ")");
            addLog("Not approved: " + kind + " " + rel + " (" + why + ")");
            fire();
            if (a == SwarmApprovals.Answer.STOPPED) throw new Stopped();
            react(CLIP_STOPPED);
            return "Not done: " + kind + " " + rel + " (" + why + ")";
        }
        if (!audit.log("approved", kind + " " + rel + " sha256=" + SwarmApprovals.sha256(op.delete ? before : op.content))) {
            addLog("Couldn't write the audit log, so " + kind + " " + rel + " was not done.");
            return "Not done: audit log couldn't be written";
        }
        // Re-check the path and the file: the approval was for this exact content.
        try {
            File again = SwarmPaths.resolve(projectDir, rel);
            boolean nowExists = Files.exists(again.toPath(), LinkOption.NOFOLLOW_LINKS);
            String nowBefore = null;
            if (nowExists) {
                if (!Files.isRegularFile(again.toPath(), LinkOption.NOFOLLOW_LINKS)) throw new IOException("not a regular file");
                nowBefore = new String(Files.readAllBytes(again.toPath()), StandardCharsets.UTF_8);
            }
            if (nowExists != exists || (before == null ? nowBefore != null : !before.equals(nowBefore))) {
                audit.log("refused", kind + " " + rel + " (file changed after the card was shown)");
                return "Not done: " + rel + " changed after the card was shown";
            }
            if (op.delete) {
                if (!audit.log("delete", rel)) return "Not done: audit log couldn't be written";
                Files.delete(again.toPath());
                addLog("Deleted " + rel);
                return "Deleted " + rel + " (approved)";
            }
            if (!audit.log("write", kind + " " + rel + " (" + op.content.getBytes(StandardCharsets.UTF_8).length + " bytes)")) {
                return "Not done: audit log couldn't be written";
            }
            File parent = again.getParentFile();
            if (parent != null && !parent.isDirectory() && !parent.mkdirs()) throw new IOException("can't make folder");
            // Check parents again after creating them (no links).
            SwarmPaths.resolve(projectDir, rel);
            atomicWrite(again, op.content.getBytes(StandardCharsets.UTF_8));
            addLog((kind.equals("create") ? "Created " : "Overwrote ") + rel);
            return (kind.equals("create") ? "Created " : "Overwrote ") + rel + " (approved)";
        } catch (SwarmPaths.Refused e) {
            audit.log("refused-path", e.getMessage());
            return "Not done: refused path (" + e.getMessage() + ")";
        } catch (IOException e) {
            addLog("Couldn't " + kind + " " + rel + ": " + e.getMessage());
            return "Not done: " + e.getMessage();
        } finally {
            fire();
        }
    }

    private void finish(String end) {
        boolean stopped = end.equals("stopped");
        synchronized (this) {
            approvals.closeAll();
            for (Task t : tasks) {
                if (t.state == State.WAITING || t.state == State.WORKING || t.state == State.NEEDS_OK) {
                    t.state = stopped ? State.STOPPED : State.FAILED;
                    if (t.result.isEmpty()) t.result = stopped ? (timedOut ? "Timed out." : "Stopped.") : "Failed.";
                }
            }
            if (planning && tasks.isEmpty() && stopped) addLog(timedOut ? "Timed out while planning." : "Stopped while planning.");
            planning = false;
            running = false;
            taskDeadline = 0;
            if (watchdog != null) watchdog.interrupt();
            int done = 0, failed = 0;
            for (Task t : tasks) {
                if (t.state == State.DONE) done++;
                if (t.state == State.FAILED) failed++;
            }
            if (stopped) status = timedOut ? "Timed out: the time limit ran out." : "Stopped.";
            else if (end.equals("failed")) status = "Failed.";
            else status = "Finished: " + done + " done" + (failed > 0 ? ", " + failed + " failed" : "") + ".";
            if (!audit.log("stop", status)) addLog("(the audit log couldn't be written for the stop)");
            addLog(status);
            save();
        }
        if (stopped) react(CLIP_STOPPED);
        else if (end.equals("failed") || status.contains("failed")) react(CLIP_FAILED);
        else react(CLIP_DONE);
        fire();
    }
}
