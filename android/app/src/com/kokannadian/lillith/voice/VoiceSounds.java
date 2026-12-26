package com.kokannadian.lillith.voice;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Mouth and breath sounds and performed scenes mixed into her speech, ported from the desktop kit
 * tools/lillith-voice/lillith_voice/sounds.py (same kinds, scenes, word rules, action regex and plan).
 * Written actions ("[slurps] Hi", "*moans*", "glck glkk") play the matching clip where they stood;
 * tags with no sound ("[seductive]") are never read out. A preset with sounds > 0 sprinkles clips
 * between sentences, never on safeword or serious ("calm") lines.
 * Pure Java (JVM-tested against plans generated from the Python).
 */
public final class VoiceSounds {
    private VoiceSounds() {}

    public static final String[] KINDS = {"throat", "suck", "gag", "gaggle", "drool", "sloppy", "kiss", "longmoan",
        "moan", "gasp", "giggle"};
    /** Whole performed scenes: only for a written action, never sprinkled. */
    public static final String[] SCENES = {"cumplay", "ride", "knees", "oops"};

    private static final String[][] WORDS = {
        {"cumplay", "\\bcum\\b.*\\b(?:chin|tits|boobs|mouth|tongue|face|play)|\\b(?:play|swish|smear|drool)\\w*\\b.*\\bcum\\b"},
        {"ride", "\\b(?:rid(?:es?|ing)|bounc(?:es?|ing)|sinks? down|climbs? on)\\b.*\\b(?:cock|dick|him|you|daddy)\\b"},
        {"knees", "\\b(?:drops?|gets?|falls?|sinks?) (?:down )?(?:to|on) (?:her|my) knees"},
        {"oops", "\\boops|\\bwardrobe malfunction|\\b(?:her|my) (?:\\w+ ){0,2}(?:top|bra|bikini|strap|dress|corset)\\b.*\\b(?:slip|fall|pop|snap|slid|gives? (?:up|way))"},
        {"throat", "^(?!.*\\b(?:clear|sore|lump|sing)).*(?:throat|\\bblow ?job|\\boral\\b)"},
        {"gaggle", "\\b(?:gag(?:s|ging)?|chok(?:es|ing))\\b.*giggl|giggl.*\\b(?:gag(?:s|ging)?|chok(?:es|ing))\\b"},
        {"sloppy", "\\bslo+p+(?:y|ily)\\b(?!.*kiss)|\\bgluck|(?:slurp|suck|drool).*\\b(?:gag|chok)|\\b(?:gag|chok).*(?:slurp|suck|drool)"},
        {"gag", "\\b(?:gag(?:s|ging)?|chok(?:es|ing))\\b(?! (?:up|back|on (?:tears|air)))"},
        {"drool", "\\bdrool|\\bslosh|\\bsmear|\\bsaliva|\\bspit(?:s|ting)?\\b"},
        {"suck", "\\b(?:suck|slurp|lick|gulp|swallow|glug)|lollipop"},
        {"kiss", "kiss|smooch|mwah|muah|smack\\w* (?:her |my )?lips|lip ?smack"},
        {"longmoan", "\\b(?:long|loud|deep|drawn|needy)\\w*\\b.*moan|moan\\w*.*\\b(?:long|loud|deep)|\\borgasm|\\bcum(?:s|ming)\\b"},
        {"moan", "moan|whimper|purr|groan|\\bmm+h?\\b"},
        {"gasp", "gasp|\\bpanting\\b|\\bpants? (?:soft|heav|hard|need)|breathes? (?:heav|hard)|sharp breath|shudder"},
        {"giggle", "giggl|laugh|chuckl|titter|teehee"},
    };
    private static final Pattern[] WORD_RE = new Pattern[WORDS.length];
    static {
        for (int i = 0; i < WORDS.length; i++) WORD_RE[i] = Pattern.compile(WORDS[i][1], Pattern.CASE_INSENSITIVE);
    }

    static final Pattern ACTION = Pattern.compile("\\*([^*\\n]{1,80})\\*|\\[((?:[a-z][a-z0-9 ,'-]{2,160}|(?=[^\\]\\n]*(?i:gag|moan|giggl|slurp|suck|drool|gasp|whimper|chok|throat))[^\\[\\]\\n]{3,160}))\\](?!\\()|((?i:\\b(?:gl+ck+|gl+kk+|(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+)(?:[\\s.\\u2026,!~-]+(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+))+)\\b(?:[\\s.\\u2026,!~-]+(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+)\\b)*[.\\u2026]*))");
    private static final Pattern NEG = Pattern.compile("\\b(?:no|not|never|stops?|stopped|without|don'?t)\\b", Pattern.CASE_INSENSITIVE);
    private static final Pattern CALM = Pattern.compile("\\b(?:safe ?word|stopping|stopped|you (?:al ?right|ok(?:ay)?)|emergency|suicid\\w*|hurt|died|"
            + "funeral|error|failed|warning|password|approv\\w*|permission|delet\\w*|battery)\\b", Pattern.CASE_INSENSITIVE);
    private static final Pattern CODE = Pattern.compile("```.*?```", Pattern.DOTALL);
    private static final Pattern WORDCH = Pattern.compile("\\w");
    private static final Map<String, Integer> WEIGHT = new HashMap<>();
    static {
        WEIGHT.put("throat", 4); WEIGHT.put("suck", 4); WEIGHT.put("gag", 3); WEIGHT.put("gaggle", 3);
        WEIGHT.put("drool", 3); WEIGHT.put("sloppy", 3); WEIGHT.put("kiss", 2); WEIGHT.put("longmoan", 5);
        WEIGHT.put("moan", 3); WEIGHT.put("gasp", 1); WEIGHT.put("giggle", 2);
    }

    /** The sound for a written action ("slurps loudly" -> "suck"), or null. */
    public static String kindOf(String action) {
        if (action == null || NEG.matcher(action).find()) return null;
        for (int i = 0; i < WORDS.length; i++) {
            if (WORD_RE[i].matcher(action).find()) return WORDS[i][0];
        }
        return null;
    }

    /** Safeword answers and serious lines: never sprinkled (and on Android, never given any sound). */
    public static boolean isCalm(String text) {
        return text != null && CALM.matcher(text).find();
    }

    public static boolean isScene(String kind) {
        return Arrays.asList(SCENES).contains(kind);
    }

    /** One planned sentence with the sound kinds that play right before and right after it. */
    public static final class Item {
        public final String text;
        public final List<String> before;
        public final List<String> after;

        Item(String text, List<String> before, List<String> after) {
            this.text = text;
            this.before = before;
            this.after = after;
        }

        @Override
        public String toString() {
            return "(" + text + ", " + before + ", " + after + ")";
        }
    }

    private static final class Kind {
        final String k;
        Kind(String k) {
            this.k = k;
        }
    }

    /**
     * sounds.plan. {@code haveClips} false = no sound clips installed: plain sentences, as before.
     * Calm lines (safeword answers, serious lines) get no sounds at all on Android.
     */
    public static List<Item> plan(String text, double chance, boolean haveClips, Random rnd) {
        List<Item> out = new ArrayList<>();
        if (!haveClips || isCalm(text)) {
            for (String c : SpeechText.splitSentences(SpeechText.cleanText(text), 120, 260)) {
                out.add(new Item(c, new ArrayList<String>(), new ArrayList<String>()));
            }
            return out;
        }
        List<Object> pieces = new ArrayList<>();
        int pos = 0;
        String src = CODE.matcher(text).replaceAll(" ").replace("**", "");
        Matcher m = ACTION.matcher(src);
        while (m.find()) {
            String k = m.group(3) != null ? "throat" : kindOf(m.group(1) != null ? m.group(1) : m.group(2));
            if (k != null) {
                pieces.add(src.substring(pos, m.start()));
                pieces.add(new Kind(k));
                pos = m.end();
            }
        }
        pieces.add(src.substring(pos));
        List<String> lead = new ArrayList<>();
        for (Object p : pieces) {
            if (p instanceof Kind) {
                String k = ((Kind) p).k;
                List<String> to = (!out.isEmpty() && lead.isEmpty()) ? out.get(out.size() - 1).after : lead;
                if (!(to.size() > 0 && to.get(to.size() - 1).equals("throat") && k.equals("throat"))) {
                    to.add(k);
                }
                continue;
            }
            for (String c : SpeechText.splitSentences(SpeechText.cleanText((String) p), 120, 260)) {
                if (!WORDCH.matcher(c).find()) continue;
                out.add(new Item(c, lead, new ArrayList<String>()));
                lead = new ArrayList<>();
            }
        }
        if (!lead.isEmpty()) out.add(new Item("", lead, new ArrayList<String>()));
        if (chance > 0 && !out.isEmpty()) {
            for (Item it : out) {
                if (!it.text.isEmpty() && it.before.isEmpty() && it.after.isEmpty() && rnd.nextDouble() < chance) {
                    it.after.add(weightedKind(rnd));
                }
            }
        }
        return out;
    }

    private static String weightedKind(Random rnd) {
        int total = 0;
        for (String k : KINDS) total += WEIGHT.get(k);
        int r = rnd.nextInt(total);
        for (String k : KINDS) {
            r -= WEIGHT.get(k);
            if (r < 0) return k;
        }
        return KINDS[KINDS.length - 1];
    }

    /**
     * Text shown in the chat and the speech bubble: her [sound tags] hidden (desktop
     * speech_text.without_sound_tags). Stored history keeps the original text.
     */
    public static String forDisplay(String text) {
        if (text == null) return null;
        StringBuilder out = new StringBuilder(text.length());
        String rest = text;
        while (true) {
            int a = rest.indexOf('[');
            if (a < 0) break;
            int n = rest.indexOf(']', a);
            if (n < 0) break;
            String tag = rest.substring(a + 1, n);
            boolean isTag = !tag.isEmpty() && tag.charAt(0) >= 'a' && tag.charAt(0) <= 'z' && tag.indexOf('[') < 0;
            out.append(rest, 0, a);
            out.append(isTag ? " " : rest.substring(a, n + 1));
            rest = rest.substring(n + 1);
        }
        out.append(rest);
        return out.toString().replaceAll("\\s+", " ").trim();
    }
}
