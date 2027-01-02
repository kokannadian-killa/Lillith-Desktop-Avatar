package com.kokannadian.lillith;

import android.content.Context;
import android.util.Log;

import com.kokannadian.lillith.voice.PocketEngine;
import com.kokannadian.lillith.voice.PocketTts;
import com.kokannadian.lillith.voice.Safeword;
import com.kokannadian.lillith.voice.SpeechQueue;
import com.kokannadian.lillith.voice.SoundBank;
import com.kokannadian.lillith.voice.VoiceChoices;

import java.io.File;

/**
 * Lillith's voice OUTPUT on Android (speaking only: no microphone, no STT).
 * Ko's cloned voice (Pocket TTS on ONNX Runtime, fully offline, models from the
 * APK assets installed by AssetInstaller) when {@link AssetInstaller#clonedVoiceReady}
 * is true and the model loads; otherwise the registered {@link VoiceFallback}, and
 * the reason is logged (tag "lillith_voice").
 *
 * <p>Typed safeword ("red" / "OOC: stop"): {@link #stop} cuts her off mid-word and
 * drops every queued line, including replies requested before it ({@link #ticket}).
 * It only stops her talking; the local AI keeps running.
 */
public final class LillithVoice {
    private static final String TAG = "lillith_voice";
    private static LillithVoice instance;

    /** Desktop "lillith" preset: temperature 0.7, seed 1234 (the same line sounds the same). */
    private static final double TEMPERATURE = 0.7;
    private static final int SEED = 1234;

    private final Context app;
    private final SpeechQueue queue;
    private final FallbackEngine fallback = new FallbackEngine();
    private volatile PocketTts tts;
    private volatile AudioTrackSink sink;
    private volatile boolean loading;
    private volatile String voiceKey;
    private volatile PocketEngine engine;
    private volatile boolean reloadWanted;
    private volatile long stoppedAt = -1;
    private volatile boolean speaking;

    public static synchronized LillithVoice get(Context c) {
        if (instance == null) instance = new LillithVoice(c.getApplicationContext());
        return instance;
    }

    private LillithVoice(Context app) {
        this.app = app;
        queue = new SpeechQueue(fallback, m -> Log.i(TAG, m));
        voiceKey = Prefs.voiceChoice(app);
        if (AssetInstaller.clonedVoiceReady(app)) {
            load();
        } else {
            Log.w(TAG, "voice: cloned voice not installed; using fallback " + AssetInstaller.fallbackVoice(app));
        }
    }

    /** The polish bot's fallback voice (Android TextToSpeech). */
    public void setFallback(VoiceFallback f) {
        fallback.impl = f;
    }

    /** The selected voice key (see {@link VoiceChoices}); "lillith" = Candi. */
    public String voice() {
        return voiceKey;
    }

    /**
     * Pick one of the voices (Setup > "Choose her voice...", Prefs.KEY_VOICE). Saved, then loaded in the
     * background; she keeps the previous voice (or the fallback) until the new one is ready.
     */
    public synchronized void setVoice(String key) {
        String k = VoiceChoices.byKey(key).key;
        Prefs.setVoiceChoice(app, k);
        if (k.equals(voiceKey) && (tts != null || loading)) return;
        voiceKey = k;
        if (!AssetInstaller.clonedVoiceReady(app)) return;
        if (loading) reloadWanted = true;
        else load();
    }

    /** Safeword hush: true for 30 s after the last stop (desktop CUE_HUSH_S), so oops clips stay quiet. */
    public boolean hushed() {
        long t = stoppedAt;
        return t >= 0 && android.os.SystemClock.elapsedRealtime() - t < 30_000;
    }

    /** True while a line is queued or being spoken. */
    public boolean talking() {
        PocketEngine e = engine;
        return speaking || !queue.idle() || (e != null && e.playing());
    }

    /** True for any typed chat message that is the safeword. */
    public static boolean isSafeword(String typed) {
        return Safeword.isTyped(typed);
    }

    /** Safeword: stop talking now and forget everything queued. */
    public void stop(String reason) {
        stoppedAt = android.os.SystemClock.elapsedRealtime();
        queue.stop(reason);
        fallback.stopNow(); // it may still be talking if the clone finished loading mid-line
    }

    /** Take when a reply is requested; pass to {@link #sayIfCurrent}. */
    public long ticket() {
        return queue.ticket();
    }

    /** False once a safeword stop happened after {@code ticket} was taken. */
    public boolean isCurrent(long ticket) {
        return queue.isCurrent(ticket);
    }

    /** Speak a reply unless a stop happened since {@code ticket}. */
    public boolean sayIfCurrent(long ticket, String text) {
        return queue.sayIfCurrent(ticket, text);
    }

    public void say(String text) {
        queue.say(text);
    }

    private void load() {
        loading = true;
        final VoiceChoices.Choice want = VoiceChoices.byKey(voiceKey);
        Thread t = new Thread(() -> {
            File dir = new File(AssetInstaller.voiceDir(app), "pocket");
            try {
                // the chosen voice's pre-baked embedding; if missing, Candi, then the previous Android voice
                VoiceChoices.Choice use = want;
                File npy = AssetInstaller.voiceEmbeddingFile(app, use.embedding);
                if (npy == null) {
                    for (String k : new String[] {VoiceChoices.DEFAULT, VoiceChoices.LEGACY}) {
                        VoiceChoices.Choice alt = VoiceChoices.byKey(k);
                        File f = AssetInstaller.voiceEmbeddingFile(app, alt.embedding);
                        if (f != null) {
                            Log.w(TAG, "voice: embedding for '" + want.key + "' missing; using '" + alt.key + "'");
                            use = alt;
                            npy = f;
                            break;
                        }
                    }
                }
                if (npy == null) throw new java.io.IOException("no voice embedding installed");
                int threads = Math.max(1, Math.min(4, Runtime.getRuntime().availableProcessors()));
                PocketTts p = new PocketTts(dir, npy, threads, use.temperature);
                p.warmUp();
                AudioTrackSink s = sink != null ? sink : new AudioTrackSink();
                PocketTts old = tts;
                PocketEngine e = engine;
                if (e == null || old == null) {
                    e = new PocketEngine(p, s, use.temperature, use.seed, m -> Log.i(TAG, m));
                } else {
                    e = new PocketEngine(p, s, use.temperature, use.seed, m -> Log.i(TAG, m));
                }
                e.setVoice(use);
                e.setSounds(new SoundBank(new File(AssetInstaller.voiceDir(app), "sfx"), null));
                tts = p;
                sink = s;
                engine = e;
                queue.setEngine(e);
                if (old != null && old != p) {
                    try {
                        old.close();
                    } catch (Exception ignored) {
                        // the new engine is already in place
                    }
                }
                Log.i(TAG, "voice: '" + use.key + "' (" + use.label + ") loaded (" + p.files() + ") in "
                        + p.loadMillis + " ms; sound clips: " + (e.sounds() != null && e.sounds().hasClips()));
            } catch (Throwable e) {
                Log.e(TAG, "voice: cloned voice failed to load (" + e + "); using fallback "
                        + AssetInstaller.fallbackVoice(app), e);
            } finally {
                loading = false;
                if (reloadWanted) {
                    reloadWanted = false;
                    load();
                }
            }
        }, "lillith-voice-load");
        t.setDaemon(true);
        t.start();
    }

    /**
     * Speak a performance line (the oops scene) only if she is not talking now; queued like any line,
     * so stop / safeword cuts it. Returns false if skipped.
     */
    public boolean sayPerformance(String text) {
        if (talking()) return false;
        queue.say(text);
        return true;
    }

    /** Wraps the polish bot's VoiceFallback; logs when none is registered yet. */
    private final class FallbackEngine implements SpeechQueue.Engine {
        volatile VoiceFallback impl;
        private boolean warned;

        @Override
        public void speak(String text, SpeechQueue.Cancel c) {
            VoiceFallback f = impl;
            if (f == null) {
                if (!warned) {
                    Log.w(TAG, "voice: no fallback voice registered (" + AssetInstaller.fallbackVoice(app)
                            + (loading ? "; cloned voice still loading" : "") + "); reply not spoken");
                    warned = true;
                }
                return;
            }
            if (!c.cancelled()) f.speak(com.kokannadian.lillith.voice.VoiceSounds.forDisplay(text));
        }

        @Override
        public void stopNow() {
            VoiceFallback f = impl;
            if (f != null) f.stop();
        }

        @Override
        public String name() {
            return "fallback";
        }
    }
}
