package com.kokannadian.lillith.qsec;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** One thing the scan noticed, with a severity and a plain-words explanation. */
public final class Finding {
    public final String id;
    public final String kind;
    public final Severity severity;
    public final String subject;
    public final String title;
    public final String explain;
    public final List<Fix> fixes;

    public Finding(String kind, Severity severity, String subject, String title, String explain, List<Fix> fixes) {
        this.kind = kind;
        this.severity = severity;
        this.subject = subject;
        this.title = title;
        this.explain = explain;
        this.fixes = Collections.unmodifiableList(new ArrayList<>(fixes));
        this.id = Integer.toHexString((kind + "|" + subject).hashCode());
    }

    /** What Lillith says about it in chat. */
    public String chatLine() {
        return "QuantumSec [" + severity + "] " + title + ": " + explain;
    }

    @Override
    public String toString() {
        return severity + " " + kind + " " + subject;
    }
}
