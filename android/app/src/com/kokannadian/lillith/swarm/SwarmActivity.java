package com.kokannadian.lillith.swarm;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import com.kokannadian.lillith.SwarmHost;
import com.kokannadian.lillith.Ui;

import java.util.List;

/**
 * Swarm screen: goal box, Start (then a confirm card), task board, live log, approval cards,
 * Stop all, and the files the run produced. Everything stays on this phone.
 * Rotation keeps the screen (configChanges); leaving it counts as "no" on any open card.
 */
public final class SwarmActivity extends Activity implements SwarmEngine.Listener {
    private final Handler main = new Handler(Looper.getMainLooper());
    private SwarmEngine engine;
    private LinearLayout col;
    private EditText goal;
    private boolean viewingFile;
    private String viewing;
    private boolean refreshQueued;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        engine = SwarmHost.engine(this);
        if (b != null && goal == null) {
            // nothing
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        engine.addListener(this);
        render();
    }

    @Override
    protected void onPause() {
        super.onPause();
        engine.removeListener(this);
        if (!isChangingConfigurations()) engine.screenLeft();
    }

    @Override
    public void changed() {
        if (refreshQueued) return;
        refreshQueued = true;
        main.postDelayed(() -> {
            refreshQueued = false;
            if (!isFinishing()) render();
        }, 150);
    }

    private TextView label(String s, int color, float sp) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextColor(color);
        t.setTextSize(sp);
        return t;
    }

    private Button btn(String s, boolean primary, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        if (primary) Ui.primary(b, false);
        else Ui.ghost(b);
        b.setOnClickListener(l);
        return b;
    }

    private void addSpaced(LinearLayout parent, View v) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = Ui.dp(this, 6);
        parent.addView(v, lp);
    }

    private void render() {
        String typed = goal != null ? goal.getText().toString() : (savedGoal == null ? "" : savedGoal);
        int scrollY = scroll != null ? scroll.getScrollY() : 0;
        col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        int pad = Ui.dp(this, 14);
        col.setPadding(pad, pad, pad, pad);
        col.addView(Ui.header(this, "Swarm", "Local helper bots, on this phone only", null));

        if (!SwarmHost.botsOn(this)) {
            LinearLayout c = Ui.card(this);
            c.addView(Ui.sectionTitle(this, "Swarm is off", 16));
            addSpaced(c, label("The swarm uses her local model to work on a goal. It is off until you turn it on. "
                    + "Bots only work inside their own folder in the app, and every file they create, change or "
                    + "delete waits for your OK.", Ui.TEXT, 14));
            addSpaced(c, btn("Turn on the swarm", true, v -> {
                SwarmHost.setBotsOn(this, true);
                render();
            }));
            addSpaced(col, c);
            setScroll(scrollY);
            return;
        }

        // Goal
        LinearLayout g = Ui.card(this);
        g.addView(Ui.sectionTitle(this, "Goal", 16));
        goal = new EditText(this);
        goal.setHint("What should the bots do? e.g. plan a weekend trip; make a packing list");
        goal.setText(typed);
        goal.setTextColor(Ui.TEXT);
        goal.setMinLines(2);
        addSpaced(g, goal);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        Button start = btn("Start", true, v -> {
            String err = engine.askStart(goal.getText().toString());
            if (err != null) message = err;
            render();
        });
        start.setEnabled(!engine.running() && !engine.confirmPending());
        Button stop = btn("Stop all", false, v -> {
            engine.stopAll();
            render();
        });
        stop.setEnabled(engine.running());
        row.addView(start);
        row.addView(stop);
        addSpaced(g, row);
        addSpaced(g, label(engine.status(), Ui.TEXT_MUTE, 13));
        if (message != null) {
            addSpaced(g, label(message, Ui.WARN, 13));
            message = null;
        }
        addSpaced(col, g);

        if (engine.confirmPending()) {
            LinearLayout c = Ui.card(this);
            c.addView(Ui.sectionTitle(this, "Start the swarm?", 16));
            addSpaced(c, label("Goal: " + engine.confirmGoal(), Ui.TEXT, 14));
            List<String[]> ct = engine.confirmTasks();
            if (ct != null) {
                StringBuilder sb = new StringBuilder("Tasks from the template:");
                for (String[] t : ct) sb.append("\n- ").append(t[0]).append(t.length > 1 && t[1] != null ? " (" + t[1] + ")" : "");
                addSpaced(c, label(sb.toString(), Ui.TEXT, 14));
            } else {
                addSpaced(c, label("She splits it into up to " + SwarmPlan.MAX_TASKS + " tasks for her bots. "
                        + "Every file they create, change or delete will ask you first.", Ui.TEXT_MUTE, 13));
            }
            addSpaced(c, btn("Start the swarm", true, v -> {
                String err = engine.confirmStart();
                if (err != null) message = err;
                render();
            }));
            addSpaced(c, btn("Cancel", false, v -> {
                engine.cancelStart();
                render();
            }));
            addSpaced(col, c);
        }

        SwarmEngine.CardView card = engine.pendingCard();
        if (card != null) {
            LinearLayout c = Ui.card(this);
            c.addView(Ui.sectionTitle(this, "Needs your OK: " + card.kind, 16));
            addSpaced(c, label("Project folder: " + card.project + "\nFile: " + card.path, Ui.TEXT, 14));
            if ("overwrite".equals(card.kind)) {
                addSpaced(c, label("Now:\n" + show(card.before), Ui.TEXT_MUTE, 13));
                addSpaced(c, label("New content:\n" + show(card.content), Ui.TEXT, 13));
            } else if ("delete".equals(card.kind)) {
                addSpaced(c, label("This deletes the file. Its content:\n" + show(card.content), Ui.TEXT, 13));
            } else {
                addSpaced(c, label("Content:\n" + show(card.content), Ui.TEXT, 13));
            }
            addSpaced(c, label("Only this exact change, once. No answer, or leaving this screen, means no.", Ui.TEXT_MUTE, 12));
            LinearLayout r = new LinearLayout(this);
            r.addView(btn("Allow", true, v -> {
                engine.answer(card.id, card.binding, true);
                render();
            }));
            r.addView(btn("Deny", false, v -> {
                engine.answer(card.id, card.binding, false);
                render();
            }));
            addSpaced(c, r);
            addSpaced(col, c);
        }

        // Board
        LinearLayout board = Ui.card(this);
        board.addView(Ui.sectionTitle(this, "Task board", 16));
        List<SwarmEngine.Task> ts = engine.tasks();
        if (ts.isEmpty()) addSpaced(board, label(engine.running() ? "Planning..." : "No tasks yet.", Ui.TEXT_MUTE, 13));
        for (SwarmEngine.Task t : ts) {
            TextView h = label(stateName(t.state) + "  ·  " + t.bot + ": " + t.title, stateColor(t.state), 14);
            h.setTypeface(Typeface.DEFAULT_BOLD);
            addSpaced(board, h);
            if (t.result != null && !t.result.isEmpty()) addSpaced(board, label(t.result, Ui.TEXT, 13));
        }
        addSpaced(col, board);

        templatesSection();

        // Files
        LinearLayout files = Ui.card(this);
        files.addView(Ui.sectionTitle(this, "Files produced" + (engine.project().isEmpty() ? "" : " (" + engine.project() + ")"), 16));
        List<String> fs = engine.files();
        if (fs.isEmpty()) addSpaced(files, label("None yet.", Ui.TEXT_MUTE, 13));
        for (String f : fs) {
            addSpaced(files, btn(f, false, v -> {
                viewingFile = true;
                viewing = f;
                render();
            }));
        }
        if (viewingFile && viewing != null) {
            addSpaced(files, label(viewing + ":\n" + engine.readFile(viewing), Ui.TEXT, 13));
            addSpaced(files, btn("Close file", false, v -> {
                viewingFile = false;
                render();
            }));
        }
        addSpaced(col, files);

        // Log
        LinearLayout lg = Ui.card(this);
        lg.addView(Ui.sectionTitle(this, "Live log", 16));
        String lt = engine.logText();
        TextView l = label(lt.isEmpty() ? "(empty)" : lt, Ui.TEXT_MUTE, 12);
        l.setTypeface(Typeface.MONOSPACE);
        addSpaced(lg, l);
        addSpaced(lg, btn("Show audit log", false, v -> {
            message = null;
            showAudit = !showAudit;
            render();
        }));
        if (showAudit) {
            TextView a = label(engine.auditTail(), Ui.TEXT_MUTE, 11);
            a.setTypeface(Typeface.MONOSPACE);
            a.setTextIsSelectable(true);
            addSpaced(lg, a);
        }
        addSpaced(col, lg);

        LinearLayout off = Ui.card(this);
        addSpaced(off, btn("Turn off the swarm", false, v -> {
            engine.stopAll();
            SwarmHost.setBotsOn(this, false);
            render();
        }));
        addSpaced(col, off);
        setScroll(scrollY);
    }

    /** Templates UI; filled in by the templates step. */
    private void templatesSection() {}

    private boolean showAudit;
    private String message;
    private String savedGoal;
    private ScrollView scroll;

    private void setScroll(int y) {
        if (scroll == null) {
            scroll = new ScrollView(this);
        } else {
            scroll.removeAllViews();
        }
        scroll.addView(col);
        setContentView(scroll);
        scroll.post(() -> scroll.scrollTo(0, y));
    }

    @Override
    protected void onSaveInstanceState(Bundle b) {
        super.onSaveInstanceState(b);
        if (goal != null) b.putString("goal", goal.getText().toString());
    }

    @Override
    protected void onRestoreInstanceState(Bundle b) {
        super.onRestoreInstanceState(b);
        savedGoal = b.getString("goal");
    }

    private static String show(String s) {
        if (s == null) return "(none)";
        return s.length() > 6000 ? s.substring(0, 6000) + "\n[...]" : s;
    }

    static String stateName(SwarmEngine.State s) {
        switch (s) {
            case WAITING: return "Waiting";
            case WORKING: return "Working";
            case NEEDS_OK: return "Needs your OK";
            case DONE: return "Done";
            case FAILED: return "Failed";
            default: return "Stopped";
        }
    }

    private static int stateColor(SwarmEngine.State s) {
        switch (s) {
            case DONE: return Ui.OK;
            case FAILED: return Ui.WARN;
            case NEEDS_OK: return Ui.PINK;
            case WORKING: return Ui.VIOLET;
            default: return Ui.TEXT_MUTE;
        }
    }
}
