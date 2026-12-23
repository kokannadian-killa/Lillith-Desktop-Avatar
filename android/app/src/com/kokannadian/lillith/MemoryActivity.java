package com.kokannadian.lillith;

import android.app.Activity;
import android.os.Bundle;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

/**
 * "What she knows": Lily's on-phone memory, grouped (people, preferences, habits, notes, recent),
 * with delete for one item, "Forget everything" and the memory on/off switch. Every deletion
 * opens a confirmation card that only a tap on Delete confirms; typed or spoken yes never does.
 * Each change writes an audit line to the app-private log. Nothing leaves the phone.
 */
public final class MemoryActivity extends Activity {
    private LinearLayout col;
    private LinearLayout list;
    private LinearLayout confirmSlot;
    private TextView stats;
    private List<MemoryLogic.Item> items = new ArrayList<>();

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        int pad = Ui.dp(this, 14);
        col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(pad, pad, pad, pad);
        col.addView(Ui.header(this, "What she knows", "Lily's memory · only on this phone", null));
        CheckBox on = new CheckBox(this);
        on.setText("Lily remembers (memory on)");
        on.setChecked(MemoryStore.enabled(this));
        on.setOnCheckedChangeListener((v, c) -> MemoryStore.setEnabled(this, c));
        col.addView(on);
        col.addView(Ui.body(this, "Turning memory off stops recalling and learning. You can still see and "
                + "forget what's saved, and saying \"forget\" in chat still works."));
        stats = Ui.body(this, "");
        col.addView(stats);
        confirmSlot = new LinearLayout(this);
        confirmSlot.setOrientation(LinearLayout.VERTICAL);
        col.addView(confirmSlot);
        Button all = new Button(this);
        all.setText("Forget everything");
        Ui.primary(all, true);
        all.setOnClickListener(v -> askForgetAll());
        col.addView(all);
        list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        col.addView(list);
        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
    }

    @Override
    protected void onResume() {
        super.onResume();
        reload();
    }

    private void reload() {
        MemoryStore.stats(this, s -> stats.setText(MemoryStore.statsLine(s)));
        MemoryStore.list(this, json -> {
            items = MemoryStore.items(json);
            render();
        });
    }

    private void render() {
        list.removeAllViews();
        if (items.isEmpty()) {
            list.addView(Ui.body(this, "Nothing saved yet, or memory isn't available."));
            return;
        }
        for (int g = 0; g < MemoryLogic.GROUPS.length; g++) {
            LinearLayout card = null;
            for (MemoryLogic.Item it : items) {
                if (MemoryLogic.groupOf(it.kind) != g) continue;
                if (card == null) {
                    card = Ui.card(this);
                    card.addView(Ui.sectionTitle(this, MemoryLogic.GROUPS[g], 15));
                    list.addView(card);
                }
                final MemoryLogic.Item item = it;
                card.addView(Ui.body(this, it.label + (it.detail == null || it.detail.isEmpty() ? "" : " — " + it.detail)));
                Button del = new Button(this);
                del.setText("Delete");
                Ui.ghost(del);
                del.setOnClickListener(v -> confirmCard("Delete this from memory?",
                        item.label + "\n\nThis can't be undone.", pd -> MemoryStore.forget(this, item.id, this::afterDelete),
                        MemoryLogic.PendingDelete.item(item.id)));
                card.addView(del);
            }
        }
    }

    interface Run {
        void run(MemoryLogic.PendingDelete pd);
    }

    private void confirmCard(String title, String detail, Run onTap, MemoryLogic.PendingDelete pd) {
        confirmSlot.removeAllViews();
        LinearLayout card = Ui.card(this);
        card.addView(Ui.sectionTitle(this, title, 15));
        card.addView(Ui.body(this, detail));
        card.addView(Ui.body(this, "Nothing is deleted until you tap Delete. Typing or saying yes doesn't confirm."));
        Button del = new Button(this);
        del.setText("Delete");
        Ui.primary(del, true);
        Button keep = new Button(this);
        keep.setText("Keep");
        Ui.ghost(keep);
        del.setOnClickListener(v -> {
            if (!pd.tapConfirm()) return;
            confirmSlot.removeAllViews();
            onTap.run(pd);
        });
        keep.setOnClickListener(v -> {
            pd.cancel();
            confirmSlot.removeAllViews();
        });
        card.addView(Ui.actionBar(this, del, keep));
        confirmSlot.addView(card);
    }

    private void afterDelete(String msg) {
        stats.setText(msg);
        reload();
    }

    /** Asks the engine for its "forget everything" confirmation; nothing is deleted until the tap. */
    private void askForgetAll() {
        MemoryStore.async(this, h -> NativeMemory.command(h, "forget everything"), null, json -> {
            MemoryLogic.Command c = MemoryLogic.parseCommand(json);
            if (c == null || !c.needsConfirm()) {
                stats.setText(c != null && !c.reply.isEmpty() ? c.reply
                        : "Memory isn't available right now; nothing was changed.");
                return;
            }
            confirmCard(c.confirmTitle == null ? "Forget everything?" : c.confirmTitle,
                    c.confirmDetail == null ? "Lily forgets everything she has learned on this phone." : c.confirmDetail,
                    pd -> MemoryStore.confirm(this, c.confirmId, this::afterDelete),
                    MemoryLogic.PendingDelete.command(c.confirmId));
        });
    }
}
