package com.kokannadian.lillith;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Share target: text shared to Lillith from another app is shown here and saved as a memory note
 * only when the user taps "Save as note". Links stay plain text and are never opened or fetched.
 * The text is capped at {@link MemoryLogic#SHARE_MAX_CHARS}.
 */
public final class ShareNoteActivity extends Activity {
    private String note = "";
    private boolean noteCut;
    private TextView status;
    private Button save;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Intent in = getIntent();
        if (in != null && Intent.ACTION_SEND.equals(in.getAction())) {
            CharSequence t = in.getCharSequenceExtra(Intent.EXTRA_TEXT);
            String subject = in.getStringExtra(Intent.EXTRA_SUBJECT);
            String raw = t == null ? "" : t.toString();
            if (raw.length() > 4 * MemoryLogic.SHARE_MAX_CHARS) raw = raw.substring(0, 4 * MemoryLogic.SHARE_MAX_CHARS);
            noteCut = MemoryLogic.shareNoteCut(raw, subject);
            note = MemoryLogic.shareNote(raw, subject);
        }
        int pad = Ui.dp(this, 14);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        col.addView(Ui.header(this, "Save to Lily's memory", "Shared text · only on this phone", null));
        String intro = note.isEmpty() ? "Nothing to save."
                : "Lily will keep this as a note if you tap Save. Links are kept as text and never opened.";
        if (noteCut) intro += " This text is longer than " + MemoryLogic.SHARE_MAX_CHARS
                + " characters, so only the first " + MemoryLogic.SHARE_MAX_CHARS + " will be saved.";
        col.addView(Ui.body(this, intro));
        TextView body = Ui.body(this, note);
        body.setTextIsSelectable(true);
        ScrollView sv = new ScrollView(this);
        sv.addView(body);
        col.addView(sv, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));
        status = Ui.body(this, "");
        col.addView(status);
        save = new Button(this);
        save.setText("Save as note");
        Ui.primary(save, false);
        save.setEnabled(!note.isEmpty() && MemoryStore.enabled(this));
        if (!MemoryStore.enabled(this)) status.setText("Memory is off. Turn it on in \"What she knows\" to save notes.");
        save.setOnClickListener(v -> {
            save.setEnabled(false);
            MemoryStore.addNote(getApplicationContext(), note, "shared", msg -> status.setText(msg));
        });
        Button close = new Button(this);
        close.setText("Close");
        Ui.ghost(close);
        close.setOnClickListener(v -> finish());
        col.addView(Ui.actionBar(this, save, close));
        setContentView(col);
    }
}
