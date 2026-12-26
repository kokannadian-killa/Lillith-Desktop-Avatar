package com.kokannadian.lillith;

import android.content.Context;
import android.content.SharedPreferences;

/** Setup choices (app-private SharedPreferences). */
final class Prefs {
    private static final String NAME = "lillith";
    static final String KEY_MODEL = "model_path";
    static final String KEY_SIZE = "size";
    static final String KEY_SETUP_DONE = "setup_done";
    static final String KEY_PIN_OFFERED = "pin_shortcut_offered";
    /** Launcher icon id ({@link IconSet#IDS}); unset = {@link IconSet#DEFAULT}. */
    static final String KEY_ICON = "icon";
    /**
     * Set while the chat model is being loaded, cleared when the load returns.
     * Still set at the next start = the process died loading it (out of memory),
     * so chat doesn't auto-load it again and suggests the smaller model.
     */
    static final String KEY_MODEL_LOADING = "model_loading";
    /** The user agreed to download the chat model over mobile data. */
    static final String KEY_MODEL_MOBILE_OK = "model_mobile_data_ok";

    /** Clip she is pinned to (settings "Pick a clip"); unset = automatic, sexy-weighted. */
    static final String KEY_PINNED_CLIP = "pinned_clip";

    /** Outfit setting (the desktop's seasonal_outfit): auto, off or an outfit id; unset = auto. */
    static final String KEY_OUTFIT = "seasonal_outfit";

    /** Let taps through her window while the keyboard is up or her chat is open (on by default). */
    static final String KEY_TAP_THROUGH = "tap_through";
    /** Lily's on-phone memory (on by default). */
    static final String KEY_MEMORY = "memory_enabled";
    /** Last idle memory compaction (epoch ms). */
    static final String KEY_MEMORY_COMPACT_MS = "memory_compact_ms";

    /** Selected voice key (VoiceChoices); unset = Candi ("lillith"). */
    static final String KEY_VOICE = "voice_choice";

    private Prefs() {}

    static SharedPreferences get(Context c) {
        return c.getSharedPreferences(NAME, Context.MODE_PRIVATE);
    }

    static String modelPath(Context c) {
        return get(c).getString(KEY_MODEL, null);
    }

    /** The chosen launcher icon id (a known one; else the default). */
    static String icon(Context c) {
        String id = get(c).getString(KEY_ICON, IconSet.DEFAULT);
        for (String k : IconSet.IDS) {
            if (k.equals(id)) return id;
        }
        return IconSet.DEFAULT;
    }

    /** Size multiplier on top of the desktop default scale (1.0 = default). */
    static float size(Context c) {
        return get(c).getFloat(KEY_SIZE, 1.0f);
    }

    /** The saved outfit setting, normalised ({@link OutfitChoice#normalize}). */
    static String outfit(Context c) {
        return OutfitChoice.normalize(get(c).getString(KEY_OUTFIT, null));
    }

    /** The pinned clip name, or null for automatic. */
    static String pinnedClip(Context c) {
        String n = get(c).getString(KEY_PINNED_CLIP, null);
        return n == null || n.isEmpty() ? null : n;
    }

    /** The chosen voice key (a known one; else the default, Candi). */
    static String voiceChoice(Context c) {
        return com.kokannadian.lillith.voice.VoiceChoices.byKey(get(c).getString(KEY_VOICE, null)).key;
    }

    static void setVoiceChoice(Context c, String key) {
        get(c).edit().putString(KEY_VOICE, com.kokannadian.lillith.voice.VoiceChoices.byKey(key).key).apply();
    }
}
