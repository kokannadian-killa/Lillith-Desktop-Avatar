package com.kokannadian.lillith;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * Chat with Lily using the on-device model (llama.cpp via JNI). No server,
 * no sockets, no network: replies are generated in this process from a GGUF
 * already on the phone, streamed token by token, with a Stop button. The
 * model download lives in {@link ModelActivity} (the Model button); nothing
 * in this class or {@link LocalLlm} touches the network or the downloader,
 * which build-apk.sh checks. No content filter or refusal layer: the persona's
 * system prompt (adults only, "red" hushes her) is the only rule set.
 */
public final class ChatActivity extends Activity {
    private static final int MAX_TURNS = 12;
    private static final List<String[]> history = new ArrayList<>();
    /** One load at a time (the chat thread waits on LocalLlm's lock anyway). */
    private static volatile boolean loading;

    private TextView log, modelLine;
    private ScrollView scroll;
    private EditText input;
    private Button send;
    private boolean thinking;
    private final StringBuilder transcript = new StringBuilder();

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        int pad = (int) (12 * getResources().getDisplayMetrics().density);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        LinearLayout top = new LinearLayout(this);
        modelLine = new TextView(this);
        modelLine.setTextSize(13);
        top.addView(modelLine, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));
        Button model = new Button(this);
        model.setText("Model");
        model.setOnClickListener(v -> startActivity(new Intent(this, ModelActivity.class)));
        top.addView(model);
        col.addView(top);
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
        send.setText("Send");
        send.setOnClickListener(v -> {
            if (thinking) LocalLlm.stop();
            else sendNow();
        });
        row.addView(input, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(send);
        col.addView(row);
        setContentView(col);
        for (String[] t : history) append(t[0], t[1]);
    }

    @Override
    protected void onResume() {
        super.onResume();
        String path = model();
        if (path == null) {
            modelLine.setText("No chat model yet");
            if (history.isEmpty()) {
                transcript.setLength(0);
                log.setText("");
                append("lily", "I don't have a mind on this phone yet. Tap Model to download one "
                        + "(or pick a .gguf you already have). After that I run entirely on your phone, offline.");
            }
            return;
        }
        modelLine.setText(new File(path).getName() + (LocalLlm.loaded(path) ? " · ready, offline" : ""));
        preload(path);
    }

    /** Loads the model in the background so the first reply doesn't wait (auto-load, every start). */
    private void preload(String path) {
        if (loading || thinking || LocalLlm.loaded(path)) return;
        if (LocalLlm.diedLoading(this, path)) {
            // the last start was killed loading it: don't crash-loop, explain instead
            Prefs.get(this).edit().remove(Prefs.KEY_MODEL_LOADING).apply();
            CrashLog.append(this, "The app died while loading the chat model " + new File(path).getName()
                    + " (most likely out of memory).");
            append("lily", "Last time my mind (" + new File(path).getName() + ") was too big to load and the "
                    + "phone shut me down. Close other apps and send me a message to try again, or tap Model "
                    + "and switch to the smaller 3B.");
            return;
        }
        loading = true;
        modelLine.setText(new File(path).getName() + " · waking up…");
        new Thread(() -> {
            String err = null;
            try {
                LocalLlm.get(getApplicationContext(), path);
            } catch (LocalLlm.LoadFailure e) {
                err = e.getMessage();
            } catch (Throwable e) {
                err = CrashLog.caught(this, "chat model load", e);
            }
            loading = false;
            final String fe = err;
            runOnUiThread(() -> {
                if (isFinishing()) return;
                modelLine.setText(new File(path).getName() + (fe == null ? " · ready, offline" : " · didn't load"));
                if (fe != null) append("lily", fe);
            });
        }, "lillith-llm-load").start();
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
    private void showPartial(String partial) {
        log.setText(transcript + "Lily: " + partial);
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
        input.setText("");
        append("user", text);
        history.add(new String[]{"user", text});
        while (history.size() > MAX_TURNS) history.remove(0);
        thinking = true;
        send.setText("Stop");
        final long voiceTicket = LillithVoice.get(this).ticket();
        final long[] lastUi = {0};
        new Thread(() -> {
            LocalLlm.Reply reply = null;
            String failure = null;
            try {
                LocalLlm llm = LocalLlm.get(getApplicationContext(), path);
                List<String[]> turns = new ArrayList<>();
                turns.add(new String[]{"system", new String(NativeEngine.nSystemPrompt(), StandardCharsets.UTF_8)});
                turns.addAll(history);
                reply = llm.chat(turns, LocalLlm.MAX_TOKENS, soFar -> {
                    long now = SystemClock.uptimeMillis();
                    if (now - lastUi[0] >= 60) { // ~16 UI updates a second at most
                        lastUi[0] = now;
                        runOnUiThread(() -> showPartial(soFar));
                    }
                    return true; // Stop goes through LocalLlm.stop()
                });
            } catch (LocalLlm.LoadFailure e) {
                failure = e.getMessage();
            } catch (OutOfMemoryError e) {
                failure = CrashLog.caught(this, "chat", e) + ". The phone ran out of memory: try the 3B model (Model).";
            } catch (Throwable e) {
                failure = "My mind tripped over something: " + CrashLog.caught(this, "chat", e)
                        + ". It's in the crash log in setup.";
            }
            final LocalLlm.Reply rp = reply;
            final String fail = failure;
            runOnUiThread(() -> finishReply(rp, fail, voiceTicket));
        }, "lillith-chat").start();
    }

    private void finishReply(LocalLlm.Reply rp, String failure, long voiceTicket) {
        thinking = false;
        send.setText("Send");
        if (isFinishing()) return;
        String path = model();
        if (path != null) modelLine.setText(new File(path).getName() + (LocalLlm.loaded(path) ? " · ready, offline" : ""));
        String text = rp == null ? "" : rp.text;
        if (rp == null || (rp.failed && text.isEmpty())) {
            log.setText(transcript);
            append("lily", failure != null ? failure : "(" + (rp != null ? rp.why : "no reply") + ")");
            return;
        }
        if (text.isEmpty()) text = "…";
        String shown = text + (rp.stopped ? " [stopped]" : "") + (rp.failed ? " [" + rp.why + "]" : "");
        log.setText(transcript);
        append("lily", shown);
        history.add(new String[]{"assistant", text});
        if (rp.stopped) return; // you stopped her: she doesn't say it out loud either
        // Dropped if "red" / "OOC: stop" came meanwhile: no voice and
        // no speech bubble over her head for a reply from before it.
        boolean current = LillithVoice.get(this).sayIfCurrent(voiceTicket, text)
                || LillithVoice.get(this).isCurrent(voiceTicket);
        if (current && OverlayService.running) {
            startService(new Intent(this, OverlayService.class)
                    .setAction(OverlayService.ACTION_SAY)
                    .putExtra(OverlayService.EXTRA_TEXT, text));
        }
    }
}
