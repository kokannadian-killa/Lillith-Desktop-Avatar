package com.kokannadian.lillith;

import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.text.DateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;

/**
 * Lillith's phone look, mirroring the desktop palette (crates/lillith-theme):
 * obsidian / plum surfaces, violet borders, violet + pink accents, soft text.
 * Pure view styling: no state, no network, no permissions.
 */
public final class Ui {
    private Ui() {}

    public static final int VOID = 0xFF050003, OBSIDIAN = 0xFF0C080B, SURFACE = 0xFF160D19,
            SURFACE_HI = 0xFF211426, BORDER = 0xFF3D1F5C, VIOLET = 0xFFA24DFF, VIOLET_DEEP = 0xFF4B1A8C,
            PINK = 0xFFFF2BD6, CRIMSON = 0xFFC4001A, TEXT = 0xFFF3E4E6, TEXT_DIM = 0xFFC9A3A8,
            TEXT_MUTE = 0xFF94767C, OK = 0xFF39FF88, WARN = 0xFFFFB02E;

    /** Tag marking a section title; {@link #cardify} starts a new card at each one. */
    private static final String SECTION = "lillith.section";

    public static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    public static GradientDrawable rounded(Context c, int fill, int stroke, float radiusDp) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(dp(c, radiusDp));
        if (stroke != 0) g.setStroke(Math.max(1, dp(c, 1)), stroke);
        return g;
    }

    private static int withAlpha(int color, int a) {
        return (a << 24) | (color & 0xFFFFFF);
    }

    /** A section title (bold, violet-tinted); starts a card when passed to {@link #cardify}. */
    public static TextView sectionTitle(Context c, String s, int sp) {
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextSize(sp);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setTextColor(TEXT);
        t.setPadding(0, dp(c, 2), 0, dp(c, 4));
        t.setTag(SECTION);
        return t;
    }

    public static TextView body(Context c, String s) {
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextSize(14.5f);
        t.setTextColor(TEXT_DIM);
        t.setLineSpacing(0, 1.12f);
        return t;
    }

    /** A rounded status pill; recolor with {@link #setPill}. */
    public static TextView pill(Context c, String text, int accent) {
        TextView t = new TextView(c);
        t.setTextSize(12);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setSingleLine(true);
        t.setEllipsize(android.text.TextUtils.TruncateAt.END);
        t.setPadding(dp(c, 10), dp(c, 4), dp(c, 10), dp(c, 4));
        setPill(t, text, accent);
        return t;
    }

    public static void setPill(TextView t, String text, int accent) {
        t.setText(text);
        t.setTextColor(accent);
        t.setBackground(rounded(t.getContext(), withAlpha(accent, 0x26), withAlpha(accent, 0x99), 14));
    }

    /** Filled violet (or crimson) pill button; the theme already gives plain Buttons this look. */
    public static Button primary(Button b, boolean danger) {
        Context c = b.getContext();
        b.setAllCaps(false);
        b.setTextColor(TEXT);
        b.setBackground(rounded(c, danger ? CRIMSON : VIOLET_DEEP, danger ? 0xFFFF3E5A : VIOLET, 22));
        return b;
    }

    /** Dark outlined pill button for secondary actions. */
    public static Button ghost(Button b) {
        Context c = b.getContext();
        b.setAllCaps(false);
        b.setTextColor(TEXT);
        b.setBackground(rounded(c, SURFACE_HI, BORDER, 22));
        b.setMinHeight(dp(c, 40));
        b.setPadding(dp(c, 14), 0, dp(c, 14), 0);
        return b;
    }

    /** A vertical card: rounded plum surface with a subtle violet border. */
    public static LinearLayout card(Context c) {
        LinearLayout l = new LinearLayout(c);
        l.setOrientation(LinearLayout.VERTICAL);
        int p = dp(c, 14);
        l.setPadding(p, dp(c, 12), p, p);
        l.setBackground(rounded(c, SURFACE, BORDER, 18));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(c, 10);
        l.setLayoutParams(lp);
        return l;
    }

    /** Branded header: violet-to-plum gradient bar, title, subtitle, and a right-hand slot for pills. */
    public static LinearLayout header(Context c, String title, String subtitle, View right) {
        // Compact header: title and subtitle share one line, the status pill sits
        // underneath, so the box stays short and leaves room for the chat.
        LinearLayout bar = new LinearLayout(c);
        bar.setOrientation(LinearLayout.VERTICAL);
        int p = dp(c, 12);
        bar.setPadding(p, dp(c, 8), p, dp(c, 8));
        GradientDrawable g = new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT,
                new int[]{0xFF2A1048, 0xFF1A0C26, 0xFF2B0C28});
        g.setCornerRadius(dp(c, 16));
        g.setStroke(Math.max(1, dp(c, 1)), VIOLET_DEEP);
        bar.setBackground(g);
        LinearLayout names = new LinearLayout(c);
        names.setOrientation(LinearLayout.HORIZONTAL);
        names.setGravity(Gravity.CENTER_VERTICAL);
        TextView t = new TextView(c);
        t.setText(title);
        t.setTextSize(20);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setTextColor(0xFFFFB8F0);
        t.setLetterSpacing(0.06f);
        t.setShadowLayer(dp(c, 8), 0, 0, PINK);
        t.setSingleLine(true);
        names.addView(t);
        if (subtitle != null) {
            TextView s = new TextView(c);
            s.setText(subtitle);
            s.setTextSize(12f);
            s.setTextColor(TEXT_DIM);
            s.setSingleLine(true);
            s.setEllipsize(android.text.TextUtils.TruncateAt.END);
            LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            sl.leftMargin = dp(c, 10);
            names.addView(s, sl);
        }
        bar.addView(names, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        if (right != null) {
            if (right instanceof TextView) {
                ((TextView) right).setSingleLine(true);
                ((TextView) right).setEllipsize(android.text.TextUtils.TruncateAt.END);
            }
            LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            rl.topMargin = dp(c, 6);
            bar.addView(right, rl);
        }
        return bar;
    }

    /** A row of equal-width buttons (quick action bar). */
    public static LinearLayout actionBar(Context c, Button... buttons) {
        LinearLayout row = new LinearLayout(c);
        row.setOrientation(LinearLayout.HORIZONTAL);
        for (int i = 0; i < buttons.length; i++) {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            if (i > 0) lp.leftMargin = dp(c, 8);
            row.addView(buttons[i], lp);
        }
        LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rl.topMargin = dp(c, 10);
        row.setLayoutParams(rl);
        return row;
    }

    /**
     * Regroups a flat setup column into cards: everything before the first
     * {@link #sectionTitle} stays on top; each section title and the views after
     * it go into one card. Direct Button children get a little spacing.
     */
    public static void cardify(LinearLayout col) {
        Context c = col.getContext();
        List<View> kids = new ArrayList<>();
        for (int i = 0; i < col.getChildCount(); i++) kids.add(col.getChildAt(i));
        col.removeAllViews();
        LinearLayout card = null;
        for (View v : kids) {
            if (SECTION.equals(v.getTag())) {
                card = card(c);
                col.addView(card);
            }
            if (card == null) {
                col.addView(v);
                continue;
            }
            card.addView(v);
            if (v instanceof Button) {
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                lp.topMargin = dp(c, 8);
                v.setLayoutParams(lp);
            }
        }
    }

    /** One chat message: caption (who, time) over a rounded bubble. Lily is violet, Ko is plum/pink. */
    public static final class Bubble {
        public final View root;
        public final TextView body;

        Bubble(View root, TextView body) {
            this.root = root;
            this.body = body;
        }
    }

    public static Bubble bubble(Context c, boolean mine, String text, long timeMs) {
        LinearLayout wrap = new LinearLayout(c);
        wrap.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams wl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        wl.topMargin = dp(c, 8);
        wrap.setLayoutParams(wl);
        LinearLayout b = new LinearLayout(c);
        b.setOrientation(LinearLayout.VERTICAL);
        b.setPadding(dp(c, 12), dp(c, 8), dp(c, 12), dp(c, 10));
        int accent = mine ? PINK : VIOLET;
        b.setBackground(rounded(c, mine ? 0xFF2A1027 : 0xFF181027, withAlpha(accent, mine ? 0x88 : 0xAA), 18));
        TextView cap = new TextView(c);
        String when = timeMs > 0 ? DateFormat.getTimeInstance(DateFormat.SHORT).format(new Date(timeMs)) : "";
        cap.setText((mine ? "You" : "Lily") + (when.isEmpty() ? "" : " · " + when));
        cap.setTextSize(11);
        cap.setTypeface(Typeface.DEFAULT_BOLD);
        cap.setTextColor(withAlpha(accent, 0xE0));
        b.addView(cap);
        TextView t = new TextView(c);
        t.setText(text);
        t.setTextSize(16);
        t.setTextColor(TEXT);
        t.setTextIsSelectable(true);
        t.setLineSpacing(0, 1.1f);
        b.addView(t);
        int max = (int) (c.getResources().getDisplayMetrics().widthPixels * 0.84f);
        b.setMinimumWidth(dp(c, 72));
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        bl.gravity = mine ? Gravity.END : Gravity.START;
        t.setMaxWidth(max);
        wrap.addView(b, bl);
        return new Bubble(wrap, t);
    }
}
