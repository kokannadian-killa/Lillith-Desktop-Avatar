package com.kokannadian.lillith.voice;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * The voices Android can speak with: the desktop kit's selectable voices (core.VOICE_CHOICES), same keys,
 * labels and descriptions, each a pre-baked Pocket TTS embedding voices/&lt;embedding&gt;.npy.
 * The default "lillith" is Candi (voices/candi.npy, speed 1.2, pitch +3.5, gap_scale 0.4).
 * "lillith_android" keeps the voice Android used before (voices/lillith.npy, classic polish), so no voice is lost.
 * Pure Java.
 */
public final class VoiceChoices {
    private VoiceChoices() {}

    /** Candi. */
    public static final String DEFAULT = "lillith";
    /** The voice Android shipped before Candi (voices/lillith.npy + classic polish). */
    public static final String LEGACY = "lillith_android";

    public static final class Choice {
        public final String key, label, description, embedding;
        public final double speed, pitch, gapScale, temperature, sounds;
        public final int seed;
        /** true: dsp.clone_level (clean clone finishing); false: classic Dsp.polish. */
        public final boolean clean;
        public final boolean selectable;

        Choice(String key, String label, String description, String embedding, double speed, double pitch,
               double gapScale, double temperature, int seed, double sounds, boolean clean, boolean selectable) {
            this.key = key;
            this.label = label;
            this.description = description;
            this.embedding = embedding;
            this.speed = speed;
            this.pitch = pitch;
            this.gapScale = gapScale;
            this.temperature = temperature;
            this.seed = seed;
            this.sounds = sounds;
            this.clean = clean;
            this.selectable = selectable;
        }
    }

    private static final List<Choice> ALL = Collections.unmodifiableList(Arrays.asList(
        new Choice(DEFAULT, "Candi", "Fast, high, giggly porn-star bimbo", "candi", 1.2, 3.5, 0.4, 0.9, 77, 0.7, true, true),
        new Choice("bimbo_carolin", "Bimbo (Carolin)", "Bubbly porn-star bimbo", "bimbo_carolin", 1.0, 0.0, 0.85, 0.9, 77, 0.6, true, true),
        new Choice("bimbo_maya", "Bimbo (Maya)", "High and breathy bimbo", "bimbo_maya", 1.0, 0.0, 0.85, 0.9, 77, 0.6, true, true),
        new Choice("bimbo_valerie", "Bimbo (Valerie)", "High and sultry bimbo", "bimbo_valerie", 1.0, 0.0, 0.85, 0.9, 77, 0.6, true, true),
        new Choice("bimbo_eve", "Bimbo (Eve)", "Lower, naughty bimbo", "bimbo_eve", 1.0, 0.0, 0.85, 0.9, 1234, 0.6, true, true),
        new Choice("lillith_deep", "Carolin (deep)", "Mysterious, deep, fuzzy, sexy (ElevenLabs Carolin the Diva), slightly higher",
                "carolin", 1.0, 0.0, 1.1, 0.7, 1234, 0.0, true, true),
        new Choice("maya", "Maya", "Intimate and sensual: soft, silky, breathy, warm, subtly flirtatious", "maya", 1.0, 0.0, 1.1, 0.7, 1234, 0.0, true, true),
        new Choice("valerie", "Valerie", "Sultry, seductive, romantic: smooth, warm, natural vocal fry, relaxed pace", "valerie", 1.0, 0.0, 1.15, 0.7, 1234, 0.0, true, true),
        new Choice("eve", "Eve", "Charmingly mischievous: sexy, warm and dreamy, ASMR", "eve", 1.0, 0.0, 1.15, 0.7, 1234, 0.0, true, true),
        new Choice("alea", "Alea", "Warm whisper: gentle, ASMR, whisper, warm, emotional", "alea", 1.0, 0.0, 1.15, 0.7, 1234, 0.0, true, true),
        new Choice("lillith_ko", "Ko's clone", "Ko's own sample, cloned", "lillith", 1.0, 0.0, 1.1, 0.7, 1234, 0.0, true, false),
        new Choice(LEGACY, "Previous Android voice", "The voice Android used before Candi (Ko's clone, classic polish)",
                "lillith", 1.0, 0.0, 1.0, 0.7, 1234, 0.0, false, true)));

    public static List<Choice> all() {
        return ALL;
    }

    /** Voices shown in the picker. */
    public static List<Choice> selectable() {
        List<Choice> out = new ArrayList<>();
        for (Choice c : ALL) if (c.selectable) out.add(c);
        return out;
    }

    /** Lookup by key; "candi" is an alias of the default; null/unknown = default (Candi). */
    public static Choice byKey(String key) {
        if (key != null) {
            String k = key.trim().toLowerCase(Locale.ROOT);
            if (k.equals("candi")) k = DEFAULT;
            for (Choice c : ALL) if (c.key.equals(k)) return c;
        }
        return ALL.get(0);
    }
}
