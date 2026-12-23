package com.kokannadian.lillith.chat;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.Toast;

import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.text.DateFormat;
import java.util.Date;
import java.util.List;

/**
 * The "New chat" and "History" buttons for the chat screen, the history list, and
 * export through the system file dialog (ACTION_CREATE_DOCUMENT: Ko picks where the file
 * goes, so no storage permission). Everything is local; this class has no network code.
 */
public final class ChatHistoryUi {
    /** What the chat screen has to do when the conversation changes underneath it. */
    public interface Host {
        /** Redraw the screen from {@link #store()}'s current chat and reseed the prompt window. */
        void onChatSwitched(ChatStore.Chat now);

        /** True while a reply is being generated (switching then would misfile it). */
        boolean busy();
    }

    public static final int REQ_EXPORT = 0x4c43;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static ChatStore store;
    private static String pendingId;
    private static ChatExport.Format pendingFormat;

    private ChatHistoryUi() {}

    /** The one store, in app-private no-backup storage (not in backups or device transfer). */
    public static synchronized ChatStore store(Context c) {
        if (store == null) store = new ChatStore(c.getApplicationContext().getNoBackupFilesDir());
        return store;
    }

    /** A row with [New chat] [History]. */
    public static View bar(final Activity a, final Host host) {
        LinearLayout row = new LinearLayout(a);
        Button fresh = new Button(a);
        fresh.setText("New chat");
        style(fresh, 0xFF4B1A8C, 0xFFA24DFF);
        fresh.setOnClickListener(v -> {
            if (host.busy()) { busy(a); return; }
            try {
                ChatStore s = store(a);
                boolean had = !s.current().messages.isEmpty();
                host.onChatSwitched(s.newChat());
                Toast.makeText(a, had ? "Started a new chat. The old one is saved in History." : "Already a fresh chat.",
                        Toast.LENGTH_SHORT).show();
            } catch (IOException e) {
                Toast.makeText(a, "Couldn't save the old chat: " + e.getMessage(), Toast.LENGTH_LONG).show();
            }
        });
        Button hist = new Button(a);
        hist.setText("History");
        style(hist, 0xFF211426, 0xFF3D1F5C);
        hist.setOnClickListener(v -> showList(a, host));
        LinearLayout.LayoutParams l1 = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        LinearLayout.LayoutParams l2 = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        l2.leftMargin = Math.round(8 * a.getResources().getDisplayMetrics().density);
        row.addView(fresh, l1);
        row.addView(hist, l2);
        return row;
    }

    /** Lillith pill button (plum fill, violet border); self-contained so the chat/ package compiles alone. */
    private static void style(Button b, int fill, int stroke) {
        float d = b.getContext().getResources().getDisplayMetrics().density;
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setStroke(Math.max(1, Math.round(d)), stroke);
        g.setCornerRadius(22 * d);
        b.setBackground(g);
        b.setTextColor(0xFFF3E4E6);
        b.setMinHeight(Math.round(40 * d));
    }

    private static void busy(Context c) {
        Toast.makeText(c, "Lily is still replying. Tap Stop first.", Toast.LENGTH_SHORT).show();
    }

    private static void showList(final Activity a, final Host host) {
        final List<ChatStore.Summary> all = store(a).list();
        if (all.isEmpty()) {
            Toast.makeText(a, "No saved chats yet.", Toast.LENGTH_SHORT).show();
            return;
        }
        String[] items = new String[all.size()];
        DateFormat df = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT);
        for (int i = 0; i < items.length; i++) {
            ChatStore.Summary s = all.get(i);
            items[i] = s.title + "\n" + df.format(new Date(s.updated)) + " · " + s.messages + " messages"
                    + (s.current ? " · open now" : "");
        }
        new AlertDialog.Builder(a).setTitle("Chat history").setItems(items, (d, which) -> showActions(a, host, all.get(which)))
                .setNegativeButton("Close", null).show();
    }

    private static void showActions(final Activity a, final Host host, final ChatStore.Summary s) {
        ChatExport.Format[] fs = ChatExport.Format.values();
        String[] items = new String[fs.length + 1];
        items[0] = s.current ? "Open (already open)" : "Open this chat";
        for (int i = 0; i < fs.length; i++) items[i + 1] = "Export as " + fs[i].label;
        new AlertDialog.Builder(a).setTitle(s.title).setItems(items, (d, which) -> {
            if (which == 0) {
                if (s.current) return;
                if (host.busy()) { busy(a); return; }
                try {
                    host.onChatSwitched(store(a).open(s.id));
                } catch (IOException e) {
                    Toast.makeText(a, "Couldn't open that chat: " + e.getMessage(), Toast.LENGTH_LONG).show();
                }
                return;
            }
            ChatStore.Chat c = store(a).read(s.id);
            if (c == null) {
                Toast.makeText(a, "That chat file was unreadable and was set aside (kept, not deleted).", Toast.LENGTH_LONG).show();
                return;
            }
            pendingId = s.id;
            pendingFormat = fs[which - 1];
            Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(pendingFormat.mime).putExtra(Intent.EXTRA_TITLE, ChatExport.fileName(c, pendingFormat));
            try {
                a.startActivityForResult(i, REQ_EXPORT);
            } catch (RuntimeException e) {
                pendingId = null;
                Toast.makeText(a, "No file picker on this phone.", Toast.LENGTH_LONG).show();
            }
        }).setNegativeButton("Back", null).show();
    }

    /** Call from Activity.onActivityResult; returns true if it was ours. */
    public static boolean onResult(final Activity a, int req, int result, Intent data) {
        if (req != REQ_EXPORT) return false;
        final String id = pendingId;
        final ChatExport.Format f = pendingFormat;
        pendingId = null;
        pendingFormat = null;
        if (result != Activity.RESULT_OK || data == null || data.getData() == null) return true; // cancelled
        final Uri uri = data.getData();
        final ChatStore.Chat c = id == null ? null : store(a).read(id);
        if (c == null || f == null) {
            Toast.makeText(a, "Export was interrupted. Please try again.", Toast.LENGTH_LONG).show();
            return true;
        }
        final Context app = a.getApplicationContext();
        final byte[] bytes = ChatExport.render(c, f).getBytes(StandardCharsets.UTF_8);
        new Thread(() -> {
            String msg;
            try (OutputStream out = app.getContentResolver().openOutputStream(uri, "wt")) {
                if (out == null) throw new IOException("can't open the file");
                out.write(bytes);
                out.flush();
                msg = "Saved " + f.ext.toUpperCase() + " export.";
            } catch (IOException | RuntimeException e) {
                msg = "Export failed: " + e.getMessage();
            }
            final String m = msg;
            MAIN.post(() -> Toast.makeText(app, m, Toast.LENGTH_LONG).show());
        }, "lillith-chat-export").start();
        return true;
    }
}
