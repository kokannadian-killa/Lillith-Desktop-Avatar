package com.kokannadian.lillith;

import android.app.Activity;
import android.app.AlertDialog;
import android.graphics.Typeface;
import android.os.Bundle;
import android.text.InputType;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;

/**
 * The editable "Model file" (pops up while a model downloads, and from chat's
 * Settings): persona / system prompt, temperature, top_p, top_k,
 * repeat_penalty, ctx size, threads and max tokens, or the raw Modelfile
 * text. Save validates and writes models/active.modelfile, which chat uses
 * from then on (and on every start); a ctx/threads change reloads the model.
 * Reset to default restores Lily's persona and the desktop sampling. Local
 * only: nothing here touches the network.
 */
public final class ModelfileActivity extends Activity {
    /** Model file name for FROM (e.g. the one downloading right now). */
    static final String EXTRA_FROM = "from";

    private EditText system, temp, topP, topK, repeat, ctx, threads, maxTok, raw;
    private TextView errors;
    private LinearLayout form;
    private Button rawBtn;
    private boolean rawMode;
    private String from;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        float dp = getResources().getDisplayMetrics().density;
        int pad = (int) (16 * dp);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        col.addView(title("Lily's model file", 22));
        col.addView(text("How she thinks and talks with the chat model. Saved on this phone only "
                + "(models/active.modelfile) and used on every start. Her one hard limit (adults only) is "
                + "always kept."));
        errors = text("");
        errors.setTextColor(0xFFFF5252);
        col.addView(errors);

        form = new LinearLayout(this);
        form.setOrientation(LinearLayout.VERTICAL);
        form.addView(label("Persona / system prompt"));
        system = edit(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        system.setMinLines(6);
        system.setMaxLines(14);
        form.addView(system);
        temp = number(form, "Temperature (0 to 2)", true);
        topP = number(form, "top_p (0 to 1)", true);
        topK = number(form, "top_k (0 = off, up to 500)", false);
        repeat = number(form, "repeat_penalty (1.0 to 2.0)", true);
        ctx = number(form, "Context size in tokens (0 = auto by RAM, or 512 to 16384)", false);
        threads = number(form, "Threads (0 = auto: big cores only)", false);
        maxTok = number(form, "Max tokens per reply (16 to 2048)", false);
        col.addView(form);

        raw = edit(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        raw.setTypeface(Typeface.MONOSPACE);
        raw.setMinLines(12);
        raw.setVisibility(View.GONE);
        col.addView(raw);

        LinearLayout row = new LinearLayout(this);
        row.addView(button("Save", v -> save()));
        rawBtn = button("Raw text", v -> toggleRaw());
        row.addView(rawBtn);
        row.addView(button("Reset to default", v -> new AlertDialog.Builder(this)
                .setTitle("Reset the model file?")
                .setMessage("Restores Lily's persona and the default settings (not saved until you tap Save).")
                .setPositiveButton("Reset", (d, w) -> show(defaults()))
                .setNegativeButton("Cancel", null)
                .show()));
        col.addView(row);
        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);

        String p = Prefs.modelPath(this);
        from = getIntent() != null && getIntent().getStringExtra(EXTRA_FROM) != null
                ? getIntent().getStringExtra(EXTRA_FROM) : p != null ? new File(p).getName() : "";
        ModelConfig c = ModelConfig.load(ModelConfig.modelsDir(this));
        if (c == null) c = defaults();
        if (b != null && b.getString("raw") != null) {
            rawMode = b.getBoolean("rawMode");
            raw.setText(b.getString("raw"));
            show(c);
            if (rawMode) setRaw(true);
        } else {
            show(c);
        }
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        ModelConfig c = rawMode ? null : fromForm(null);
        out.putBoolean("rawMode", rawMode);
        out.putString("raw", rawMode ? raw.getText().toString() : c != null ? c.toText() : raw.getText().toString());
    }

    private ModelConfig defaults() {
        return ModelConfig.defaults(new String(NativeEngine.nSystemPrompt(), StandardCharsets.UTF_8), from);
    }

    private void show(ModelConfig c) {
        system.setText(c.system);
        temp.setText(fmt(c.temperature));
        topP.setText(fmt(c.topP));
        topK.setText(String.valueOf(c.topK));
        repeat.setText(fmt(c.repeatPenalty));
        ctx.setText(String.valueOf(c.ctx));
        threads.setText(String.valueOf(c.threads));
        maxTok.setText(String.valueOf(c.maxTokens));
        raw.setText(c.toText());
        errors.setText("");
    }

    private static String fmt(float f) {
        return String.format(Locale.US, "%s", f);
    }

    /** The form's values, or null (and the reason in {@code why[0]}) when a number doesn't parse. */
    private ModelConfig fromForm(String[] why) {
        ModelConfig c = new ModelConfig();
        c.from = from == null ? "" : from;
        c.system = system.getText().toString();
        try {
            c.temperature = Float.parseFloat(temp.getText().toString().trim());
            c.topP = Float.parseFloat(topP.getText().toString().trim());
            c.topK = Integer.parseInt(topK.getText().toString().trim());
            c.repeatPenalty = Float.parseFloat(repeat.getText().toString().trim());
            c.ctx = Integer.parseInt(ctx.getText().toString().trim());
            c.threads = Integer.parseInt(threads.getText().toString().trim());
            c.maxTokens = Integer.parseInt(maxTok.getText().toString().trim());
        } catch (NumberFormatException e) {
            if (why != null) why[0] = "Every setting needs a number.";
            return null;
        }
        return c;
    }

    private ModelConfig current(String[] why) {
        if (!rawMode) return fromForm(why);
        try {
            ModelConfig c = ModelConfig.parse(raw.getText().toString());
            if (c.from.isEmpty()) c.from = from == null ? "" : from;
            return c;
        } catch (ModelConfig.ParseError e) {
            why[0] = e.getMessage();
            return null;
        }
    }

    private void toggleRaw() {
        String[] why = {null};
        ModelConfig c = current(why);
        if (c == null) {
            errors.setText(why[0]);
            return;
        }
        show(c);
        setRaw(!rawMode);
    }

    private void setRaw(boolean on) {
        rawMode = on;
        form.setVisibility(on ? View.GONE : View.VISIBLE);
        raw.setVisibility(on ? View.VISIBLE : View.GONE);
        rawBtn.setText(on ? "Form" : "Raw text");
    }

    private void save() {
        String[] why = {null};
        ModelConfig c = current(why);
        if (c == null) {
            errors.setText(why[0]);
            return;
        }
        c.system = ModelConfig.withHardLimit(c.system);
        List<String> p = c.problems();
        if (!p.isEmpty()) {
            errors.setText(String.join("\n", p));
            return;
        }
        ModelConfig old = ModelConfig.load(ModelConfig.modelsDir(this));
        try {
            c.save(ModelConfig.modelsDir(this));
        } catch (Exception e) {
            errors.setText("Couldn't save: " + CrashLog.caught(this, "save model file", e));
            return;
        }
        boolean reload = old == null || old.ctx != c.ctx || old.threads != c.threads;
        if (reload) {
            // ctx / threads are load-time settings: reload in the background (waits for a reply in flight)
            final android.content.Context app = getApplicationContext();
            new Thread(() -> {
                LocalLlm.unload();
                LocalLlm.preload(app, null);
            }, "lillith-llm-reload").start();
        }
        android.widget.Toast.makeText(this, reload ? "Saved. Reloading the model with the new settings…"
                : "Saved. Her next reply uses it.", android.widget.Toast.LENGTH_SHORT).show();
        finish();
    }

    private EditText number(LinearLayout parent, String label, boolean decimal) {
        parent.addView(label(label));
        EditText e = edit(InputType.TYPE_CLASS_NUMBER | (decimal ? InputType.TYPE_NUMBER_FLAG_DECIMAL : 0));
        parent.addView(e);
        return e;
    }

    private EditText edit(int type) {
        EditText e = new EditText(this);
        e.setInputType(type);
        e.setTextSize(15);
        return e;
    }

    private TextView label(String s) {
        TextView t = text(s);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, (int) (10 * getResources().getDisplayMetrics().density), 0, 0);
        return t;
    }

    private TextView title(String s, int sp) {
        TextView t = text(s);
        t.setTextSize(sp);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        return t;
    }

    private TextView text(String s) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(15);
        return t;
    }

    private Button button(String s, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setOnClickListener(l);
        return b;
    }
}
