package com.kokannadian.lillith.voice;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

/**
 * The selectable voices, same keys/labels/descriptions as the desktop kit's voice_choices()
 * (tools/lillith-voice/lillith_voice/core.py). The first five are Pocket TTS clones of the original ElevenLabs
 * previews (Carolin +1.0 st, the rest unmodified), pre-baked as voices/&lt;embedding&gt;.npy in the APK assets;
 * "lillith_ko" is Ko's own clone (voices/lillith.npy). All use the clean chain {@link Dsp#cloneLevel}.
 */
public final class VoiceChoices {
    private VoiceChoices() {}

    /** Carolin. */
    public static final String DEFAULT = "lillith";
    /** Ko's own clone. */
    public static final String KO = "lillith_ko";

    public static final class Choice {
        public final String key, label, description, embedding;
        /** Clean clone chain (always true for these voices; classic polish only for the legacy build). */
        public final boolean clean = true;
        /** Pause scale (desktop gap_scale). */
        public final double gapScale;
        public final boolean selectable;

        Choice(String key, String label, String description, String embedding, double gapScale, boolean selectable) {
            this.key = key;
            this.label = label;
            this.description = description;
            this.embedding = embedding;
            this.gapScale = gapScale;
            this.selectable = selectable;
        }
    }

    private static final List<Choice> ALL = Collections.unmodifiableList(Arrays.asList(
        new Choice(DEFAULT, "Carolin", "Mysterious, deep, fuzzy, sexy (ElevenLabs Carolin the Diva), slightly higher",
                "carolin", 1.1, true),
        new Choice("maya", "Maya", "Intimate and sensual: soft, silky, breathy, warm, subtly flirtatious", "maya", 1.1, true),
        new Choice("valerie", "Valerie",
                "Sultry, seductive, romantic: smooth, warm, natural vocal fry, relaxed pace", "valerie", 1.15, true),
        new Choice("eve", "Eve", "Charmingly mischievous: sexy, warm and dreamy, ASMR", "eve", 1.15, true),
        new Choice("alea", "Alea", "Warm whisper: gentle, ASMR, whisper, warm, emotional", "alea", 1.15, true),
        new Choice(KO, "Ko's clone", "Ko's own sample, cloned", "lillith", 1.1, false)));

    /** All voices including Ko's own clone. */
    public static List<Choice> all() {
        return ALL;
    }

    /** The 5 voices shown in a picker (Carolin first/default); Ko's clone stays available by key. */
    public static List<Choice> selectable() {
        List<Choice> out = new ArrayList<>();
        for (Choice c : ALL) if (c.selectable) out.add(c);
        return out;
    }

    /** Lookup by key; "carolin" is an alias of the default; null/unknown = default (Carolin). */
    public static Choice byKey(String key) {
        if (key != null) {
            String k = key.trim().toLowerCase(java.util.Locale.ROOT);
            if (k.equals("carolin")) k = DEFAULT;
            for (Choice c : ALL) if (c.key.equals(k)) return c;
        }
        return ALL.get(0);
    }
}
