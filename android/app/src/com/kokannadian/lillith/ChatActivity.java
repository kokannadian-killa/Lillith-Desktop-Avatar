package com.kokannadian.lillith;

import com.kokannadian.lillith.swarm.ProposalDisplay;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import com.kokannadian.lillith.chat.ChatHistoryUi;
import com.kokannadian.lillith.chat.ChatStore;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * Chat with Lily using the on-device model (llama.cpp via JNI). No server,
 * no sockets, no network: replies are generated in this process from a GGUF
 * already on the phone, streamed token by token, with a Stop button. The
 * persona and sampling come from the active model file ({@link ModelConfig},
 * Settings button). The model download lives behind the Model button; nothing
 * in this class or {@link LocalLlm} touches the network or the downloader,
 * which build-apk.sh checks. No content filter or refusal layer: the persona
 * (adults only, "red" hushes her) is the only rule set.
 *
 * Rotation doesn't recreate it (configChanges); the reply in flight and the
 * history are process-wide, so a reply always lands in the live window (or
 * just in the history if chat was closed) and can't be sent twice.
 */
public final class ChatActivity extends Activity implements ChatHistoryUi.Host {
    private static final int MAX_TURNS = 12;
    private static final List<String[]> history = new ArrayList<>();
    /** A reply is being generated (process-wide: survives the window going away). */
    static volatile boolean thinking; // package-visible: the swarm waits while chat uses the model
    /** Chat window started (visible), for idle memory compaction. */
    static volatile boolean chatVisible;
    /** A memory reply is being prepared (command check / recall). */
    private static volatile boolean memoryBusy;
    /** The window on screen, if any (UI thread only). */
    private static ChatActivity live;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static String partial;
    /** The prompt window has been filled from the saved chat (once per process). */
    private static boolean seeded;

    private TextView modelLine;
    /** Message bubbles, oldest first; the streaming reply is the last child while one is in flight. */
    private LinearLayout msgs;
    private TextView partialBody;
    private View partialRoot;
    private ScrollView scroll;
    private EditText input;
    private Button send;
    private final SystemStatusAsk statusAsk = new SystemStatusAsk();

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        live = this;
        int pad = Ui.dp(this, 12);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        // Header: Lillith title + live model state pill, Settings / Model actions.
        modelLine = Ui.pill(this, "", Ui.VIOLET);
        Button settings = new Button(this);
        settings.setText("Settings");
        Ui.ghost(settings);
        settings.setOnClickListener(v -> startActivity(new Intent(this, ModelfileActivity.class)));
        Button model = new Button(this);
        model.setText("Model");
        Ui.ghost(model);
        model.setOnClickListener(v -> startActivity(new Intent(this, ModelActivity.class)));
        col.addView(Ui.header(this, "Lillith", "Chat with Lily · on this phone, offline", modelLine));
        col.addView(Ui.actionBar(this, settings, model));
        View hist = ChatHistoryUi.bar(this, this);
        LinearLayout.LayoutParams hl = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        hl.topMargin = Ui.dp(this, 8);
        col.addView(hist, hl);
        msgs = new LinearLayout(this);
        msgs.setOrientation(LinearLayout.VERTICAL);
        msgs.setPadding(0, 0, 0, Ui.dp(this, 8));
        scroll = new ScrollView(this);
        scroll.addView(msgs);
        LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f);
        sl.topMargin = Ui.dp(this, 6);
        col.addView(scroll, sl);
        // Composer: rounded input + pill Send / Stop.
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(Ui.dp(this, 6), Ui.dp(this, 4), Ui.dp(this, 6), Ui.dp(this, 4));
        row.setBackground(Ui.rounded(this, Ui.SURFACE, Ui.BORDER, 28));
        input = new EditText(this);
        input.setHint("Say something to Lily…");
        input.setImeOptions(EditorInfo.IME_ACTION_SEND);
        input.setSingleLine(true);
        input.setBackground(null);
        input.setTextColor(Ui.TEXT);
        input.setHintTextColor(Ui.TEXT_MUTE);
        input.setOnEditorActionListener((v, id, e) -> {
            sendNow();
            return true;
        });
        send = new Button(this);
        send.setOnClickListener(v -> {
            if (thinking) LocalLlm.stop();
            else sendNow();
        });
        row.addView(input, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(send);
        LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        rl.topMargin = Ui.dp(this, 6);
        col.addView(row, rl);
        setContentView(col);
        onChatSwitched(ChatHistoryUi.store(this).current()); // last conversation comes back on open
        if (thinking && partial != null) showPartial(partial);
        showSend(thinking);
    }

    /** Send is a violet pill; while a reply streams it becomes a crimson Stop. */
    private void showSend(boolean stop) {
        send.setText(stop ? "Stop" : "Send");
        Ui.primary(send, stop);
    }

    @Override
    protected void onStop() {
        chatVisible = false;
        MemoryIdle.schedule(this);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        if (live == this) live = null;
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        chatVisible = true;
        live = this;
        String path = model();
        if (path == null) {
            modelLine.setText("No chat model yet");
            boolean empty;
            synchronized (history) {
                empty = history.isEmpty();
            }
            if (empty && msgs.getChildCount() == 0) {
                append("lily", "I don't have a mind on this phone yet. Tap Model to download one "
                        + "(or pick a .gguf you already have). After that I run entirely on your phone, offline.");
            }
            return;
        }
        showModelLine(path);
        if (!LocalLlm.loaded(path) && !LocalLlm.loading && !thinking) {
            modelLine.setText(new File(path).getName() + " · waking up…");
            LocalLlm.preload(this, err -> MAIN.post(() -> {
                ChatActivity a = live;
                if (a == null) return;
                String p = a.model();
                if (p != null) a.showModelLine(p);
                if (err != null) a.append("lily", err);
            }));
        }
    }

    /** Chat history: show this saved chat and make its last turns the prompt window. */
    @Override
    public void onChatSwitched(ChatStore.Chat now) {
        if (!seeded || !thinking) {
            seeded = true;
            synchronized (history) {
                history.clear();
                int from = Math.max(0, now.messages.size() - MAX_TURNS);
                for (ChatStore.Message m : now.messages.subList(from, now.messages.size())) {
                    history.add(new String[]{m.role, m.text});
                }
            }
        }
        msgs.removeAllViews();
        partialRoot = null;
        partialBody = null;
        for (ChatStore.Message m : now.messages) {
            Ui.Bubble bb = Ui.bubble(this, "user".equals(m.role), "user".equals(m.role) ? m.text : ProposalDisplay.visible(m.text, true), m.time);
            msgs.addView(bb.root);
        }
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    @Override
    public boolean busy() {
        return thinking;
    }

    /** A reply (or memory step) is in progress; for idle memory compaction. */
    static boolean generating() {
        return thinking || memoryBusy;
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        if (!ChatHistoryUi.onResult(this, req, res, data)) super.onActivityResult(req, res, data);
    }

    private void showModelLine(String path) {
        modelLine.setText(new File(path).getName() + (LocalLlm.loaded(path) ? " · ready, offline"
                : LocalLlm.loading ? " · waking up…" : ""));
    }

    private String model() {
        String p = Prefs.modelPath(this);
        return p != null && new File(p).isFile() ? p : null;
    }

    private void append(String who, String text) {
        if ("lily".equals(who)) text = com.kokannadian.lillith.voice.VoiceSounds.forDisplay(text);
        dropPartial();
        msgs.addView(Ui.bubble(this, "user".equals(who), text, System.currentTimeMillis()).root);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    /** Shows the reply as it streams in (below the finished transcript). */
    private void showPartial(String p) {
        p = com.kokannadian.lillith.voice.VoiceSounds.forDisplay(p);
        if (partialBody == null) {
            Ui.Bubble bb = Ui.bubble(this, false, p, System.currentTimeMillis());
            partialRoot = bb.root;
            partialBody = bb.body;
            msgs.addView(partialRoot);
        } else {
            partialBody.setText(p);
        }
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    /** A reply asked for a device action: says a card is waiting. The button only opens Device access; it never approves. */
    private void showReviewNotice() {
        append("lily", "I asked to do something on your phone. Nothing happens until you say yes on its card.");
        Button review = new Button(this);
        review.setText("Review request");
        review.setOnClickListener(v -> {
            try {
                startActivity(new Intent(this, DeviceAccessActivity.class));
            } catch (RuntimeException ignored) {
            }
        });
        msgs.addView(review);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    /** Removes the streaming bubble (the finished reply is appended as a normal one). */
    private void dropPartial() {
        if (partialRoot != null) msgs.removeView(partialRoot);
        partialRoot = null;
        partialBody = null;
    }

    private void sendNow() {
        String text = input.getText().toString().trim();
        String path = model();
        if (LillithVoice.isSafeword(text)) { // before the "thinking" guard: works mid-reply
            input.setText("");
            append("user", text);
            LillithVoice.get(this).stop("typed safeword"); // hushes her speech only
            DeviceAccessHost.safeword(this); // drops pending device-access cards and proposals
            return;
        }
        if (text.isEmpty() || thinking) return;
        if (path == null) {
            // No model: memory commands (forget, etc.) still work and are answered without
            // the model. Anything else gets the usual "No model yet" notice. The safeword
            // was already handled above and never reaches memory.
            final String noModelText = text;
            final Context noModelApp = getApplicationContext();
            thinking = true;
            memoryBusy = true;
            new Thread(() -> {
                MemoryLogic.Plan plan;
                try {
                    plan = MemoryLogic.route(noModelText, false, MemoryStore.enabled(noModelApp), MemoryStore.backend(noModelApp));
                } catch (Throwable e) {
                    plan = new MemoryLogic.Plan(MemoryLogic.Route.CHAT, null);
                }
                memoryBusy = false;
                if (plan.route == MemoryLogic.Route.MEMORY_REPLY) {
                    final MemoryLogic.Command c = plan.command;
                    MAIN.post(() -> {
                        input.setText("");
                        append("user", noModelText);
                    });
                    memoryReply(noModelApp, c);
                    return;
                }
                MAIN.post(() -> {
                    thinking = false;
                    append("lily", "No model yet. Tap Model to download one or pick a .gguf file.");
                });
            }, "lillith-memory-nomodel").start();
            return;
        }
        final Context app0 = getApplicationContext();
        thinking = true;
        partial = "";
        input.setText("");
        append("user", text);
        if (SystemStatusPrefs.enabled(this) && OverlayService.running) {
            String clip = statusAsk.clipFor(text, android.os.SystemClock.elapsedRealtime());
            if (clip != null) {
                startService(new Intent(this, OverlayService.class)
                        .setAction(OverlayService.ACTION_REACT)
                        .putExtra(OverlayService.EXTRA_CLIP, clip));
            }
        }
        final List<String[]> turns = new ArrayList<>();
        synchronized (history) {
            history.add(new String[]{"user", text});
            saveTurn(app0, "user", text);
            while (history.size() > MAX_TURNS) history.remove(0);
            turns.addAll(history);
        }
        showSend(true);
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
        final Context app = app0;
        final long voiceTicket = LillithVoice.get(app).ticket();
        final long[] lastUi = {0};
        new Thread(() -> {
            LocalLlm.Reply reply = null;
            String failure = null;
            try {
                ModelConfig cfg = ModelConfig.active(app);
                LocalLlm llm = LocalLlm.get(app, path, cfg);
                String prompt = cfg.system;
                if (SystemStatusPrefs.enabled(app)) {
                    String status = SystemStatusReader.read(app).chatContext();
                    if (status != null) prompt = prompt + "\n\n" + status;
                }
                try {
                    int budget = MemoryLogic.recallBudget(llm.nCtx, cfg.maxTokens, prompt, turns);
                    if (budget > 0) prompt = MemoryLogic.withMemory(prompt, MemoryStore.recall(app, text, budget), budget);
                } catch (Throwable e) {
                    CrashLog.caught(app, "memory recall", e);
                }
                prompt = prompt + DeviceAccessHost.promptNote(app); // how to ask for a device action (only while device access is on)
                turns.add(0, new String[]{"system", prompt});
                // Stay inside a 2,048-token context: <= 1,500 prompt tokens.
                PromptBudget.fit(turns, PromptBudget.budget(cfg.maxTokens));
                reply = llm.chat(turns, cfg, soFar -> {
                    long now = SystemClock.uptimeMillis();
                    if (now - lastUi[0] >= 60) { // ~16 UI updates a second at most
                        lastUi[0] = now;
                        MAIN.post(() -> {
                            partial = soFar;
                            if (live != null && thinking) live.showPartial(ProposalDisplay.visible(soFar, false));
                        });
                    }
                    return true; // Stop goes through LocalLlm.stop()
                });
            } catch (LocalLlm.LoadFailure e) {
                failure = e.getMessage();
            } catch (OutOfMemoryError e) {
                failure = CrashLog.caught(app, "chat", e) + ". The phone ran out of memory: try the 3B model (Model).";
            } catch (Throwable e) {
                failure = "My mind tripped over something: " + CrashLog.caught(app, "chat", e)
                        + ". It's in the crash log in setup.";
            }
            String text2 = reply == null ? "" : reply.text;
            if (reply != null && !(reply.failed && text2.isEmpty())) {
                if (!reply.stopped && !text2.isEmpty()) MemoryStore.learn(app, text, ProposalDisplay.visible(text2, true));
                String kept2 = text2.isEmpty() ? "…" : ProposalDisplay.visible(text2, true);
                synchronized (history) {
                    history.add(new String[]{"assistant", kept2});
                    saveTurn(app, "assistant", kept2);
                }
            }
            final LocalLlm.Reply rp = reply;
            final String fail = failure;
            MAIN.post(() -> finishReply(app, rp, fail, voiceTicket));
        }, "lillith-chat").start();
    }

    /** Saved to the phone before generation starts / as soon as the reply is done. A disk error never blocks chat. */
    private static void saveTurn(Context app, String role, String text) {
        try {
            ChatHistoryUi.store(app).append(role, text);
        } catch (java.io.IOException e) {
            CrashLog.caught(app, "chat-history", e);
        }
    }

    /** UI thread. Works with or without a chat window on screen. */
    private static void finishReply(Context app, LocalLlm.Reply rp, String failure, long voiceTicket) {
        thinking = false;
        partial = null;
        ChatActivity a = live;
        String text = rp == null ? "" : rp.text;
        // Proposal blocks are never shown, spoken or saved; the proposal check below reads the original.
        final String shown = ProposalDisplay.visible(text, true);
        boolean failed = rp == null || (rp.failed && text.isEmpty());
        if (a != null && !a.isFinishing() && !a.isDestroyed()) {
            a.showSend(false);
            String path = a.model();
            if (path != null) a.showModelLine(path);
            a.dropPartial();
            if (failed) {
                a.append("lily", failure != null ? failure : "(" + (rp != null ? rp.why : "no reply") + ")");
            } else {
                a.append("lily", (shown.isEmpty() ? "…" : shown) + (rp.stopped ? " [stopped]" : "")
                        + (rp.failed ? " [" + rp.why + "]" : ""));
            }
        }
        // Proposals in her reply only become approval cards; none if the reply was stopped or a safeword came meanwhile.
        if (!failed && rp != null && !rp.stopped && !text.isEmpty() && LillithVoice.get(app).isCurrent(voiceTicket)) {
            if (DeviceAccessHost.lillithReply(app, text) > 0 && a != null && !a.isFinishing() && !a.isDestroyed()) {
                a.showReviewNotice();
            }
        }
        if (failed || rp.stopped || text.isEmpty()) return; // stopped: she doesn't say it out loud either
        // Dropped if "red" / "OOC: stop" came meanwhile: no voice and
        // no speech bubble over her head for a reply from before it.
        boolean current = LillithVoice.get(app).sayIfCurrent(voiceTicket, shown)
                || LillithVoice.get(app).isCurrent(voiceTicket);
        if (current && OverlayService.running) {
            app.startService(new Intent(app, OverlayService.class)
                    .setAction(OverlayService.ACTION_SAY)
                    .putExtra(OverlayService.EXTRA_TEXT, shown));
        }
    }
}
