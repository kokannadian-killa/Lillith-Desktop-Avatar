package com.kokannadian.lillith;

import java.util.ArrayList;
import java.util.List;

/**
 * The outfit setting (the desktop's seasonal_outfit: "auto" by date, "off", or an outfit id) and
 * the list the overlay publishes. Pure logic, no Android classes. The engine (Rust, JNI
 * {@link NativeEngine#nSetOutfit}) does the wearing; see docs/OUTFIT_COVERAGE.md.
 */
final class OutfitChoice {
    /** File in filesDir the overlay writes: one outfit per line, "id TAB name TAB 1|0". */
    static final String OUTFITS_FILE = "outfits.txt";
    static final String AUTO = "auto";
    static final String OFF = "off";
    static final String NOT_IN_SET = " (not in this set)";

    /** One selectable outfit. */
    static final class Outfit {
        final String id;
        final String name;
        /** Any of its clips is in the loaded set (the clip pack has arrived). */
        final boolean installed;

        Outfit(String id, String name, boolean installed) {
            this.id = id;
            this.name = name;
            this.installed = installed;
        }
    }

    private OutfitChoice() {}

    /** The bundled assets/seasons.toml outfits, used until the overlay has published the real list. */
    static List<Outfit> fallback() {
        List<Outfit> l = new ArrayList<>();
        l.add(new Outfit("halloween", "Micro Witch (Halloween)", true));
        l.add(new Outfit("xmas", "Santa Bikini (Christmas)", true));
        l.add(new Outfit("newyear", "New Year Sparkle", true));
        l.add(new Outfit("valentines", "Heart Straps (Valentine's)", true));
        l.add(new Outfit("spring", "Spring Blossom", true));
        l.add(new Outfit("summer", "String Bikini (Summer)", true));
        return l;
    }

    /** Parses the published list ("id TAB name TAB 1|0" per line); empty/garbled gives the fallback. */
    static List<Outfit> parse(String text) {
        List<Outfit> out = new ArrayList<>();
        if (text != null) {
            for (String line : text.split("\n")) {
                String[] f = line.split("\t", -1);
                if (f.length < 3 || !validId(f[0].trim())) continue;
                String name = f[1].trim().isEmpty() ? f[0].trim() : f[1].trim();
                out.add(new Outfit(f[0].trim(), name, "1".equals(f[2].trim())));
            }
        }
        if (out.isEmpty()) return fallback();
        out.sort((a, b) -> Integer.compare(rank(a.id), rank(b.id)));
        return out;
    }

    /** Picker order: Halloween, Christmas, New Year, Valentine's, Spring, Summer (unknown ids last). */
    static final String[] ORDER = {"halloween", "xmas", "newyear", "valentines", "spring", "summer"};

    static int rank(String id) {
        for (int i = 0; i < ORDER.length; i++) {
            if (ORDER[i].equals(id)) return i;
        }
        return ORDER.length;
    }

    /** An outfit id is a short word of letters, digits, - and _ (so it can't carry a path or markup). */
    static boolean validId(String id) {
        if (id == null || id.isEmpty() || id.length() > 40) return false;
        for (int i = 0; i < id.length(); i++) {
            char c = id.charAt(i);
            if (!(c >= 'a' && c <= 'z') && !(c >= 'A' && c <= 'Z') && !(c >= '0' && c <= '9') && c != '_' && c != '-') {
                return false;
            }
        }
        return true;
    }

    /** What is stored: null/blank = auto, "auto"/"off" in any case, else the trimmed id (kept even if unknown). */
    static String normalize(String saved) {
        if (saved == null) return AUTO;
        String t = saved.trim();
        if (t.isEmpty() || t.equalsIgnoreCase(AUTO)) return AUTO;
        if (t.equalsIgnoreCase(OFF)) return OFF;
        return validId(t) ? t : AUTO;
    }

    /** The values of the picker rows, in order: auto, off, then each outfit. */
    static List<String> values(List<Outfit> outfits) {
        List<String> v = new ArrayList<>();
        v.add(AUTO);
        v.add(OFF);
        for (Outfit o : outfits) v.add(o.id);
        return v;
    }

    /** Picker row text. An outfit without clips yet says so (its pick still saves). */
    static String rowLabel(String value, List<Outfit> outfits) {
        if (AUTO.equals(value)) return "Auto (by date)";
        if (OFF.equals(value)) return "Off (base outfit)";
        Outfit o = find(value, outfits);
        if (o == null) return value + NOT_IN_SET;
        return o.installed ? o.name : o.name + NOT_IN_SET;
    }

    /** Index of the saved pick among {@link #values}; a saved id the set doesn't list is appended by the caller. */
    static int checkedIndex(String saved, List<Outfit> outfits) {
        return values(outfits).indexOf(normalize(saved));
    }

    /** The picker rows: {@link #values}, plus the saved pick at the end if the list doesn't know it. */
    static List<String> rowValues(String saved, List<Outfit> outfits) {
        List<String> v = values(outfits);
        String s = normalize(saved);
        if (!v.contains(s)) v.add(s);
        return v;
    }

    /** The settings status line. */
    static String status(String saved, List<Outfit> outfits) {
        String s = normalize(saved);
        if (AUTO.equals(s)) return "Auto: she wears the outfit for today's date (seasons.toml windows).";
        if (OFF.equals(s)) return "Off: she wears her base outfit.";
        Outfit o = find(s, outfits);
        String name = o != null ? o.name : s;
        if (o != null && o.installed) return "Locked: " + name + " stays her outfit until you change it.";
        return "Locked: " + name + " is saved, but its clips aren't installed yet" + NOT_IN_SET
                + "; she wears it once they are.";
    }

    static boolean isInstalled(String id, List<Outfit> outfits) {
        Outfit o = find(id, outfits);
        return o != null && o.installed;
    }

    static Outfit find(String id, List<Outfit> outfits) {
        for (Outfit o : outfits) {
            if (o.id.equals(id)) return o;
        }
        return null;
    }
}
