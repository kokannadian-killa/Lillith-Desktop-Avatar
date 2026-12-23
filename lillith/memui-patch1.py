import os
os.chdir('/workspace/lillith/wt-android-memory-ui/android/app/src/com/kokannadian/lillith')
p='MemoryStore.java'; s=open(p).read()
s=s.replace("    private static final MemoryLogic.Backend BACKEND = null;\n","")
open(p,'w').write(s)
p='Prefs.java'; s=open(p).read()
s=s.replace("    private Prefs() {}", """    /** Lily's on-phone memory (on by default). */
    static final String KEY_MEMORY = "memory_enabled";
    /** Last idle memory compaction (epoch ms). */
    static final String KEY_MEMORY_COMPACT_MS = "memory_compact_ms";

    private Prefs() {}""",1)
open(p,'w').write(s)

p='ChatActivity.java'; s=open(p).read()
def rep(a,b):
    global s
    assert s.count(a)==1, a
    s=s.replace(a,b)
rep("""    private static volatile boolean thinking;""","""    private static volatile boolean thinking;
    /** Chat window started (visible), for idle memory compaction. */
    static volatile boolean chatVisible;
    /** A memory reply is being prepared (command check / recall). */
    private static volatile boolean memoryBusy;""")
rep("""    protected void onResume() {
        super.onResume();""","""    protected void onResume() {
        super.onResume();
        chatVisible = true;""")
rep("""    @Override
    protected void onDestroy() {""","""    @Override
    protected void onStop() {
        chatVisible = false;
        MemoryIdle.schedule(this);
        super.onStop();
    }

    @Override
    protected void onDestroy() {""")
rep("""        showSend(true);
        final Context app = getApplicationContext();""","""        showSend(true);
        final Context app = getApplicationContext();
        memoryBusy = true;
        new Thread(() -> {
            MemoryLogic.Plan plan;
            try {
                plan = MemoryLogic.route(text, false, MemoryStore.enabled(app), MemoryStore.backend(app));
            } catch (Throwable e) {
                plan = new MemoryLogic.Plan(MemoryLogic.Route.CHAT, null);
            }
            memoryBusy = false;
            if (plan.route == MemoryLogic.Route.MEMORY_REPLY) {
                memoryReply(app, plan.command);
                return;
            }
            MAIN.post(() -> generate(app, path, text, turns));
        }, "lillith-memory-turn").start();
    }

    /** A memory command answered without the model. A confirmation is a tap-only card. */
    private static void memoryReply(Context app, MemoryLogic.Command c) {
        MAIN.post(() -> {
            thinking = false;
            ChatActivity a = live;
            if (a != null && !a.isFinishing() && !a.isDestroyed()) {
                a.showSend(false);
                a.append("lily", c.reply.isEmpty() ? "…" : c.reply);
                if (c.needsConfirm()) a.showConfirmCard(c);
            }
            saveTurn(app, "assistant", c.reply.isEmpty() ? "…" : c.reply);
            synchronized (history) {
                history.add(new String[]{"assistant", c.reply.isEmpty() ? "…" : c.reply});
            }
        });
    }

    /** Tap-only confirmation card for a memory deletion. Typed or spoken yes never confirms. */
    private void showConfirmCard(MemoryLogic.Command c) {
        final MemoryLogic.PendingDelete pd = MemoryLogic.PendingDelete.command(c.confirmId);
        final LinearLayout card = Ui.card(this);
        card.addView(Ui.sectionTitle(this, c.confirmTitle == null ? "Delete from memory?" : c.confirmTitle, 15));
        if (c.confirmDetail != null) card.addView(Ui.body(this, c.confirmDetail));
        card.addView(Ui.body(this, "Nothing is deleted until you tap Delete. Typing or saying yes doesn't confirm."));
        Button del = new Button(this);
        del.setText("Delete");
        Ui.primary(del, true);
        Button keep = new Button(this);
        keep.setText("Keep");
        Ui.ghost(keep);
        del.setOnClickListener(v -> {
            if (!pd.tapConfirm()) return;
            del.setEnabled(false);
            keep.setEnabled(false);
            MemoryStore.confirm(getApplicationContext(), c.confirmId, msg -> {
                msgs.removeView(card);
                append("lily", msg);
            });
        });
        keep.setOnClickListener(v -> {
            pd.cancel();
            msgs.removeView(card);
            append("lily", "Okay, I kept it.");
        });
        card.addView(Ui.actionBar(this, del, keep));
        msgs.addView(card);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    /** Model reply (unchanged flow), with recalled memory added to the system prompt. */
    private void generate(Context app0, String path, String text, List<String[]> turns) {
        final Context app = app0;""")
rep("""                turns.add(0, new String[]{"system", prompt});""","""                try {
                    int budget = MemoryLogic.recallBudget(llm.nCtx, cfg.maxTokens, prompt, turns);
                    if (budget > 0) prompt = MemoryLogic.withMemory(prompt, MemoryStore.recall(app, text, budget), budget);
                } catch (Throwable e) {
                    CrashLog.caught(app, "memory recall", e);
                }
                turns.add(0, new String[]{"system", prompt});""")
rep("""            if (reply != null && !(reply.failed && text2.isEmpty())) {
                synchronized (history) {""","""            if (reply != null && !(reply.failed && text2.isEmpty())) {
                if (!reply.stopped && !text2.isEmpty()) MemoryStore.learn(app, text, text2);
                synchronized (history) {""")
open(p,'w').write(s)
print("patched")
