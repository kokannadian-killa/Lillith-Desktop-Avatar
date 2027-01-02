package com.kokannadian.lillith;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import com.kokannadian.lillith.swarm.DeviceAccess;

import java.util.List;

/**
 * Device access screen (X11): file access in folders picked with the system folder picker, opening
 * apps, and Termux commands. Everything is off by default. Every action shows an approval card
 * with exactly what will happen, and only a tap on Yes on that card runs it, once.
 * Opened from Setup and the long-press menu. Not exported.
 */
public final class DeviceAccessActivity extends Activity {
    private static final int REQ_TREE = 71;
    private DeviceAccess access;
    private LinearLayout col;
    private String tree;
    private String message;
    private String result;
    /** An approved action is running in the background. */
    private boolean busy;
    /** What was typed in each field, kept when the screen is redrawn. */
    private final java.util.Map<String, String> typed = new java.util.HashMap<>();

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        access = DeviceAccessHost.access(this);
        List<String> t = DeviceAccessHost.trees(this);
        tree = t.isEmpty() ? null : t.get(0);
        render();
    }

    private TextView label(String s, int color, float sp) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextColor(color);
        t.setTextSize(sp);
        return t;
    }

    private Button btn(String s, Button.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        b.setOnClickListener(l);
        return b;
    }

    private EditText field(final String hint) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setTextColor(Ui.TEXT);
        String was = typed.get(hint);
        if (was != null) e.setText(was);
        e.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence c, int a, int b, int n) {}
            public void onTextChanged(CharSequence c, int a, int b, int n) {}
            public void afterTextChanged(android.text.Editable t) { typed.put(hint, t.toString()); }
        });
        return e;
    }

    private CheckBox sw(String text, final String key, boolean checked, boolean enabled) {
        CheckBox c = new CheckBox(this);
        c.setText(text);
        c.setTextColor(Ui.TEXT);
        c.setChecked(checked);
        c.setEnabled(enabled);
        c.setOnClickListener(v -> {
            boolean on = c.isChecked();
            if (on != saved(key) && !access.setSwitch(key, on)) message = "Audit log couldn't be written; the switch was not changed.";
            render();
        });
        return c;
    }

    private boolean saved(String key) {
        return Prefs.get(this).getBoolean(key, false);
    }

    private void propose(DeviceAccess.Card c) {
        render();
    }

    private void fail(DeviceAccess.Refused e) {
        message = e.getMessage();
        render();
    }

    private void render() {
        col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        int pad = Ui.dp(this, 14);
        col.setPadding(pad, pad, pad, pad);
        col.addView(Ui.header(this, "Device access", "Files, apps and Termux, only when you say so", null));
        if (message != null) {
            col.addView(label(message, Ui.WARN, 13));
            message = null;
        }

        LinearLayout s = Ui.card(this);
        s.addView(Ui.sectionTitle(this, "Switches (all off by default)", 16));
        boolean m = access.master();
        s.addView(sw("Allow Lillith to use files, apps and Termux", DeviceAccess.KEY_MASTER, m, true));
        s.addView(sw("Files in folders I pick", DeviceAccess.KEY_FILES, saved(DeviceAccess.KEY_FILES), m));
        s.addView(sw("Open apps", DeviceAccess.KEY_APPS, saved(DeviceAccess.KEY_APPS), m));
        s.addView(sw("Termux commands", DeviceAccess.KEY_TERMUX, saved(DeviceAccess.KEY_TERMUX), m));
        s.addView(label("Every action, even listing, shows a card with exactly what will happen. Only your tap on "
                + "Yes on that card runs it, and only once. Lillith's own words can never approve.", Ui.TEXT_MUTE, 12));
        if (access.stopped()) {
            s.addView(label("Stop all is on: actions are blocked. This stays on after the app or phone restarts, until you allow actions again.", Ui.WARN, 13));
            s.addView(btn("Allow actions again", v -> {
                if (!access.allowAgain()) message = "Audit log couldn't be written.";
                render();
            }));
        } else {
            s.addView(btn("Stop all", v -> {
                access.stopAll();
                render();
            }));
        }
        col.addView(s);

        // Pending card
        DeviceAccess.Card card = access.pendingCard();
        if (card != null) {
            LinearLayout c = Ui.card(this);
            c.addView(Ui.sectionTitle(this, "Allow this?", 16));
            c.addView(label(card.text, Ui.TEXT, 14));
            final String id = card.id, binding = card.binding;
            Button yes = btn("Yes, do exactly this", v -> {
                if (busy) return;
                busy = true;
                result = "Working...";
                // Files and folders can be slow (cloud folders), so not on the screen's thread.
                new Thread(() -> {
                    final String r = access.approve(id, binding);
                    runOnUiThread(() -> {
                        busy = false;
                        result = r;
                        if (!isFinishing() && !isDestroyed()) render();
                    });
                }, "lillith-device-access").start();
                v.setEnabled(false);
            });
            yes.setEnabled(!busy);
            // Ignore taps that arrive while another app covers this button.
            yes.setFilterTouchesWhenObscured(true);
            c.addView(yes);
            c.addView(btn("No", v -> {
                access.deny(id, binding);
                render();
            }));
            col.addView(c);
        }
        int waiting = access.queuedProposals();
        if (waiting > 0 && access.pendingCard() == null) waiting = access.queuedProposals();
        if (waiting > 0) {
            col.addView(label(waiting + " proposal" + (waiting == 1 ? "" : "s") + " from Lillith or her swarm waiting. "
                    + "Each gets its own card, one at a time.", Ui.TEXT_MUTE, 12));
        }
        if (result != null) {
            LinearLayout c = Ui.card(this);
            c.addView(Ui.sectionTitle(this, "Result", 16));
            TextView t = label(result, Ui.TEXT, 13);
            t.setTextIsSelectable(true);
            c.addView(t);
            col.addView(c);
        }

        // Files
        LinearLayout f = Ui.card(this);
        f.addView(Ui.sectionTitle(this, "Files", 16));
        f.addView(label("Only folders you pick with Android's folder picker can be used.", Ui.TEXT_MUTE, 12));
        f.addView(btn("Pick a folder...", v -> {
            try {
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION), REQ_TREE);
            } catch (RuntimeException e) {
                message = "No folder picker on this phone.";
                render();
            }
        }));
        final List<String> trees = DeviceAccessHost.trees(this);
        for (final String t : trees) {
            Button b = btn((t.equals(tree) ? "● " : "○ ") + Uri.decode(t), v -> {
                tree = t;
                render();
            });
            f.addView(b);
            f.addView(btn("Forget this folder", v -> {
                DeviceAccessHost.forgetTree(this, t);
                if (t.equals(tree)) tree = null;
                render();
            }));
        }
        if (tree == null && !trees.isEmpty()) tree = trees.get(0);
        final EditText path = field("Path inside the picked folder, e.g. notes/todo.txt");
        final EditText content = field("Content (for create / overwrite)");
        f.addView(path);
        f.addView(content);
        f.addView(btn("List folder", v -> {
            try { propose(access.proposeList(tree == null ? "" : tree, path.getText().toString())); }
            catch (DeviceAccess.Refused e) { fail(e); }
        }));
        f.addView(btn("Read file", v -> {
            try { propose(access.proposeRead(tree == null ? "" : tree, path.getText().toString())); }
            catch (DeviceAccess.Refused e) { fail(e); }
        }));
        f.addView(btn("Create file", v -> {
            try { propose(access.proposeWrite(tree == null ? "" : tree, path.getText().toString(), content.getText().toString(), false)); }
            catch (DeviceAccess.Refused e) { fail(e); }
        }));
        f.addView(btn("Overwrite file", v -> {
            try { propose(access.proposeWrite(tree == null ? "" : tree, path.getText().toString(), content.getText().toString(), true)); }
            catch (DeviceAccess.Refused e) { fail(e); }
        }));
        f.addView(btn("Delete file", v -> {
            try { propose(access.proposeDelete(tree == null ? "" : tree, path.getText().toString())); }
            catch (DeviceAccess.Refused e) { fail(e); }
        }));
        col.addView(f);

        // Apps
        LinearLayout a = Ui.card(this);
        a.addView(Ui.sectionTitle(this, "Apps", 16));
        a.addView(btn("List apps", v -> {
            try { propose(access.proposeApps()); } catch (DeviceAccess.Refused e) { fail(e); }
        }));
        final EditText pkg = field("Package name, e.g. org.example.app");
        a.addView(pkg);
        a.addView(btn("Open app", v -> {
            try { propose(access.proposeOpen(pkg.getText().toString().trim())); } catch (DeviceAccess.Refused e) { fail(e); }
        }));
        col.addView(a);

        // Termux
        LinearLayout x = Ui.card(this);
        x.addView(Ui.sectionTitle(this, "Termux", 16));
        x.addView(label("Needs Termux installed, the \"Run commands in Termux\" permission granted to Lillith, and "
                + "allow-external-apps=true in ~/.termux/termux.properties (then restart Termux). Commands run in the "
                + "background in Termux; output is not shown here.", Ui.TEXT_MUTE, 12));
        final EditText cmd = field("Command, run by bash -c");
        final EditText wd = field("Working folder (default /data/data/com.termux/files/home)");
        x.addView(cmd);
        x.addView(wd);
        x.addView(btn("Run in Termux", v -> {
            try { propose(access.proposeTermux(cmd.getText().toString(), wd.getText().toString())); }
            catch (DeviceAccess.Refused e) { fail(e); }
        }));
        col.addView(x);

        String tout = access.termuxOutputText();
        if (!tout.isEmpty()) {
            LinearLayout o = Ui.card(this);
            o.addView(Ui.sectionTitle(this, "Termux output", 16));
            o.addView(label("Shown only. Nothing in this output can start or approve an action.", Ui.TEXT_MUTE, 12));
            TextView ot = label(tout, Ui.TEXT, 12);
            ot.setTextIsSelectable(true);
            ot.setTypeface(android.graphics.Typeface.MONOSPACE);
            o.addView(ot);
            o.addView(btn("Refresh", v -> render()));
            col.addView(o);
        }

        LinearLayout l = Ui.card(this);
        l.addView(Ui.sectionTitle(this, "Log", 16));
        l.addView(label(access.logText(), Ui.TEXT_MUTE, 12));
        col.addView(l);

        ScrollView sv = new ScrollView(this);
        sv.addView(col);
        setContentView(sv);
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req != REQ_TREE || res != RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        try {
            getContentResolver().takePersistableUriPermission(uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            DeviceAccessHost.addTree(this, uri);
            tree = uri.toString();
        } catch (RuntimeException e) {
            message = "Couldn't keep access to that folder: " + e.getMessage();
        }
        render();
    }
}
