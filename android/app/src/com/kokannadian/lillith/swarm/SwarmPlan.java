package com.kokannadian.lillith.swarm;

import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Splitting a goal into tasks, following the desktop engine (crates/lillith-learn/src/swarm/coordinator.rs):
 * the model's plan as a numbered / bulleted list (or a JSON array of strings), else a deterministic
 * split of the goal on lines, ';' and " then ". Model output is untrusted: titles are cleaned and capped.
 */
final class SwarmPlan {
    static final int MAX_TASKS = 4;
    static final int MAX_TITLE = 160;
    /** Named bots, in round-robin order. */
    static final String[] BOTS = {"Nyx", "Raven", "Vesper", "Lilith-2"};

    private SwarmPlan() {}

    static final class Planned {
        final String title;
        String bot;
        Planned(String title) {
            this.title = title;
        }
    }

    static String planPrompt(String goal) {
        return "Split the user's goal into 2 to " + MAX_TASKS + " small tasks that can each be done by writing "
                + "text files. Reply with only a numbered list, one task per line, nothing else.\n\nGoal: " + goal;
    }

    private static final Pattern LIST = Pattern.compile("^\\s*(?:\\d{1,2}\\s*[.):\\-]|[-*\u2022])\\s+(.+)$");

    static String cleanTitle(String t) {
        if (t == null) return "";
        String s = t.replaceAll("[\\p{Cntrl}]", " ").replaceAll("\\s+", " ").trim();
        s = s.replaceAll("^[\"'`]+|[\"'`]+$", "").trim();
        if (s.length() > MAX_TITLE) s = s.substring(0, MAX_TITLE).trim();
        return s;
    }

    /** Tasks from the model reply; empty when nothing usable was found. */
    static List<Planned> parsePlan(String text, int max) {
        List<Planned> out = new ArrayList<>();
        if (text == null) return out;
        int lb = text.indexOf('[');
        int rb = text.lastIndexOf(']');
        if (lb >= 0 && rb > lb) {
            String inner = text.substring(lb + 1, rb);
            if (!inner.contains("{") && !inner.contains("[")) {
                Matcher m = Pattern.compile("\"((?:[^\"\\\\]|\\\\.)*)\"").matcher(inner);
                if (m.replaceAll("").replaceAll("[\\s,]", "").isEmpty()) {
                    Matcher m2 = Pattern.compile("\"((?:[^\"\\\\]|\\\\.)*)\"").matcher(inner);
                    while (m2.find()) {
                        String t = cleanTitle(m2.group(1).replace("\\\"", "\"").replace("\\\\", "\\"));
                        if (!t.isEmpty()) out.add(new Planned(t));
                    }
                }
            }
        }
        if (out.isEmpty()) {
            for (String l : text.split("\\r?\\n")) {
                Matcher m = LIST.matcher(l);
                if (m.matches()) {
                    String t = cleanTitle(m.group(1));
                    if (!t.isEmpty()) out.add(new Planned(t));
                }
            }
        }
        List<Planned> dedup = new ArrayList<>();
        for (Planned p : out) {
            boolean seen = false;
            for (Planned q : dedup) if (q.title.equalsIgnoreCase(p.title)) seen = true;
            if (!seen) dedup.add(p);
        }
        if (dedup.size() > max) dedup = new ArrayList<>(dedup.subList(0, max));
        return dedup;
    }

    /** Deterministic split: lines, then ';', then " then "; the whole goal when nothing splits it. */
    static List<Planned> fallbackPlan(String goal, int max) {
        List<String> parts = new ArrayList<>();
        if (goal != null) {
            for (String line : goal.split("\\r?\\n")) {
                for (String a : line.split(";")) {
                    for (String b : a.split("(?i)\\s+then\\s+")) {
                        String t = cleanTitle(b);
                        if (!t.isEmpty()) parts.add(t);
                    }
                }
            }
        }
        if (parts.isEmpty()) {
            String t = cleanTitle(goal);
            parts.add(t.isEmpty() ? "Work on the goal" : t);
        }
        List<Planned> out = new ArrayList<>();
        for (String t : parts) {
            if (out.size() >= Math.max(1, max)) break;
            out.add(new Planned(t));
        }
        return out;
    }

    /** Round robin over the named bots. */
    static void assign(List<Planned> tasks) {
        for (int i = 0; i < tasks.size(); i++) tasks.get(i).bot = BOTS[i % BOTS.length];
    }
}
