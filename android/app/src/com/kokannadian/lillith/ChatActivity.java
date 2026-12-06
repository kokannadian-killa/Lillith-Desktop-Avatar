package com.kokannadian.lillith;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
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
    private static volatile boolean thinking;
    /** The window on screen, if any (UI thread only). */
    private static ChatActivity live;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static String partial;
    /** The prompt window has been filled from the saved chat (once per process). */
    private static boolean seeded;

    private TextView log, modelLine;
    private ScrollView scroll;
    private EditText input;
    private Button send;
    private final StringBuilder transcript = new StringBuilder();
    private final SystemStatusAsk statusAsk = new SystemStatusAsk();

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        live = this;
        int pad = (int) (12 * getResources().getDisplayMetrics().density);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        LinearLayout top = new LinearLayout(this);
        modelLine = new TextView(this);
        modelLine.setTextSize(13);
        top.addView(modelLine, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));
        Button settings = new Button(this);
        settings.setText("Settings");
        settings.setAllCaps(false);
        settings.setOnClickListener(v -> startActivity(new Intent(this, ModelfileActivity.class)));
        top.addView(settings);
        Button model = new Button(this);
        model.setText("Model");
        model.setAllCaps(false);
        model.setOnClickListener(v -> startActivity(new Intent(this, ModelActivity.class)));
        top.addView(model);
        col.addView(top);
        col.addView(ChatHistoryUi.bar(this, this));
        log = new TextView(this);
        log.setTextSize(16);
        log.setTextIsSelectable(true);
        scroll = new ScrollView(this);
        scroll.addView(log);
        col.addView(scroll, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));
        LinearLayout row = new LinearLayout(this);
        input = new EditText(this);
        input.setHint("Say something to Lily…");
        input.setImeOptions(EditorInfo.IME_ACTION_SEND);
        input.setSingleLine(true);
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
        col.addView(row);
        setContentView(col);
        onChatSwitched(ChatHistoryUi.store(this).current()); // last conversation comes back on open
        if (thinking && partial != null) showPartial(partial);
        send.setText(thinking ? "Stop" : "Send");
    }

    @Override
    protected void onDestroy() {
        if (live == this) live = null;
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        live = this;
        String path = model();
        if (path == null) {
            modelLine.setText("No chat model yet");
            boolean empty;
            synchronized (history) {
                empty = history.isEmpty();
            }
            if (empty && transcript.length() == 0) {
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
        transcript.setLength(0);
        for (ChatStore.Message m : now.messages) {
            transcript.append("user".equals(m.role) ? "You: " : "Lily: ").append(m.text).append("\n\n");
        }
        log.setText(transcript);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    @Override
    public boolean busy() {
        return thinking;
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
        transcript.append("user".equals(who) ? "You: " : "Lily: ").append(text).append("\n\n");
        log.setText(transcript);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    /** Shows the reply as it streams in (below the finished transcript). */
    private void showPartial(String p) {
        log.setText(transcript + "Lily: " + p);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    private void sendNow() {
        String text = input.getText().toString().trim();
        String path = model();
        if (LillithVoice.isSafeword(text)) { // before the "thinking" guard: works mid-reply
            input.setText("");
            append("user", text);
            LillithVoice.get(this).stop("typed safeword"); // hushes her speech only
            return;
        }
        if (text.isEmpty() || thinking) return;
        if (path == null) {
            append("lily", "No model yet. Tap Model to download one or pick a .gguf file.");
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
        send.setText("Stop");
        final Context app = getApplicationContext();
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
                turns.add(0, new String[]{"system", prompt});
                reply = llm.chat(turns, cfg, soFar -> {
                    long now = SystemClock.uptimeMillis();
                    if (now - lastUi[0] >= 60) { // ~16 UI updates a second at most
                        lastUi[0] = now;
                        MAIN.post(() -> {
                            partial = soFar;
                            if (live != null && thinking) live.showPartial(soFar);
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
                synchronized (history) {
                    history.add(new String[]{"assistant", text2.isEmpty() ? "…" : text2});
                    saveTurn(app, "assistant", text2.isEmpty() ? "…" : text2);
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
        boolean failed = rp == null || (rp.failed && text.isEmpty());
        if (a != null && !a.isFinishing() && !a.isDestroyed()) {
            a.send.setText("Send");
            String path = a.model();
            if (path != null) a.showModelLine(path);
            a.log.setText(a.transcript);
            if (failed) {
                a.append("lily", failure != null ? failure : "(" + (rp != null ? rp.why : "no reply") + ")");
            } else {
                a.append("lily", (text.isEmpty() ? "…" : text) + (rp.stopped ? " [stopped]" : "")
                        + (rp.failed ? " [" + rp.why + "]" : ""));
            }
        }
        if (failed || rp.stopped || text.isEmpty()) return; // stopped: she doesn't say it out loud either
        // Dropped if "red" / "OOC: stop" came meanwhile: no voice and
        // no speech bubble over her head for a reply from before it.
        boolean current = LillithVoice.get(app).sayIfCurrent(voiceTicket, text)
                || LillithVoice.get(app).isCurrent(voiceTicket);
        if (current && OverlayService.running) {
            app.startService(new Intent(app, OverlayService.class)
                    .setAction(OverlayService.ACTION_SAY)
                    .putExtra(OverlayService.EXTRA_TEXT, text));
        }
    }
}
