package com.kokannadian.lillith;

import java.util.Arrays;
import java.util.List;

/** JVM tests for the outfit setting and picker list (no Android classes). Run with android/outfit-tests.sh. */
public final class OutfitChoiceTests {
    private static int fails = 0, checks = 0;

    static void eq(String what, Object want, Object got) {
        checks++;
        if (!want.equals(got)) {
            fails++;
            System.out.println("FAIL " + what + ": want " + want + " got " + got);
        } else {
            System.out.println("  ok   " + what);
        }
    }

    public static void main(String[] a) {
        // persistence: what is saved reads back the same (auto is the default)
        eq("unset is auto", "auto", OutfitChoice.normalize(null));
        eq("blank is auto", "auto", OutfitChoice.normalize("  "));
        eq("AUTO any case", "auto", OutfitChoice.normalize("Auto"));
        eq("OFF any case", "off", OutfitChoice.normalize(" OFF "));
        eq("an id is kept", "summer", OutfitChoice.normalize("summer"));
        eq("an unknown id is kept (stays saved)", "someday", OutfitChoice.normalize("someday"));
        eq("a path-like value falls back to auto", "auto", OutfitChoice.normalize("../etc"));
        eq("normalize is idempotent", "xmas", OutfitChoice.normalize(OutfitChoice.normalize("xmas")));

        // the published list
        List<OutfitChoice.Outfit> l = OutfitChoice.parse(
                "halloween\tMicro Witch (Halloween)\t1\nxmas\tSanta Bikini (Christmas)\t0\nbad id\tx\t1\nspring\t\t1\n");
        eq("three valid outfits parsed", 3, l.size());
        eq("installed flag 1", true, l.get(0).installed);
        eq("installed flag 0", false, l.get(1).installed);
        eq("blank name falls back to the id", "spring", l.get(2).name);
        eq("no list gives the six bundled outfits", 6, OutfitChoice.parse(null).size());
        eq("garbage gives the bundled outfits", 6, OutfitChoice.parse("nonsense").size());

        // picker rows: auto, off, each outfit; the pick is checked
        eq("rows", Arrays.asList("auto", "off", "halloween", "xmas", "spring"), OutfitChoice.values(l));
        eq("auto row text", "Auto (by date)", OutfitChoice.rowLabel("auto", l));
        eq("off row text", "Off (base outfit)", OutfitChoice.rowLabel("off", l));
        eq("installed outfit row", "Micro Witch (Halloween)", OutfitChoice.rowLabel("halloween", l));
        eq("clip pack not arrived: not in this set", "Santa Bikini (Christmas) (not in this set)", OutfitChoice.rowLabel("xmas", l));
        eq("checked index of a hand pick", 3, OutfitChoice.checkedIndex("xmas", l));
        eq("checked index of auto", 0, OutfitChoice.checkedIndex(null, l));
        List<String> rows = OutfitChoice.rowValues("summer", l);
        eq("a saved pick the list lacks is appended", "summer", rows.get(rows.size() - 1));
        eq("and shows as not in this set", "summer (not in this set)", OutfitChoice.rowLabel("summer", l));
        eq("rows keep the list when the pick is known", 5, OutfitChoice.rowValues("halloween", l).size());

        // status line
        eq("auto status", true, OutfitChoice.status("auto", l).startsWith("Auto"));
        eq("off status", true, OutfitChoice.status("off", l).startsWith("Off"));
        eq("locked status", "Locked: Micro Witch (Halloween) stays her outfit until you change it.",
                OutfitChoice.status("halloween", l));
        eq("saved but missing status", true, OutfitChoice.status("xmas", l).contains("not in this set"));
        eq("unknown outfit stays saved", true, OutfitChoice.status("summer", l).startsWith("Locked: summer is saved"));

        System.out.println("OutfitChoiceTests: " + checks + " checks, " + fails + " failed");
        if (fails > 0) System.exit(1);
        System.out.println("OutfitChoiceTests: all passed");
    }
}
