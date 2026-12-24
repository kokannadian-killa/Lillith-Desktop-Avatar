//! `LEARN` audit lines (docs/SELF_LEARNING.md §2):
//! `<ts>\tLEARN\t<op>\t<topic>\tnote=<id>`. Never the note text.

use std::path::Path;

/// `YYYY-MM-DDTHH:MM:SSZ` for Unix seconds `t`.
pub fn utc(t: f64) -> String {
    let secs = t.max(0.0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn col(s: &str) -> String {
    lillith_core::launch_audit::one_column(s)
        .chars()
        .take(64)
        .collect()
}

/// One audit line (with the trailing newline).
pub fn line(t: f64, op: &str, topic: &str, note_id: &str) -> String {
    format!(
        "{}\tLEARN\t{}\t{}\tnote={}\n",
        utc(t),
        col(op),
        col(topic),
        col(note_id)
    )
}

/// An online research trip line (§5.1, §5.3):
/// `<ts>\t<STATE>\tonline_research\tcard=<id>\t<field>\t…`. Each field is
/// one column (tabs and newlines flattened), cut to 2048 chars so a long URL
/// list can't swamp the log.
pub fn online_line(t: f64, state: &str, card: &str, fields: &[String]) -> String {
    card_line(
        t,
        state,
        lillith_core::soul_contract::ONLINE_RESEARCH_KIND,
        card,
        fields,
    )
}

/// A practice-sandbox card line (§6):
/// `<ts>\t<STATE>\tsandbox_run\tcard=<id>\t<field>\t…` (same columns and
/// caps as [`online_line`]; the fields carry `job=`, `step=`, `hash=` and
/// `argv=`).
pub fn sandbox_line(t: f64, state: &str, card: &str, fields: &[String]) -> String {
    card_line(
        t,
        state,
        lillith_core::soul_contract::SANDBOX_RUN_KIND,
        card,
        fields,
    )
}

/// Appends a practice-sandbox card line to `log` (0600 when created).
/// Fail-closed like [`record_online`]: no `PROPOSED` line, no card.
pub fn record_sandbox(
    log: Option<&Path>,
    state: &str,
    card: &str,
    fields: &[String],
) -> std::io::Result<()> {
    let Some(log) = log else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no audit log path",
        ));
    };
    write_line(log, &sandbox_line(crate::now_s(), state, card, fields))
}

fn card_line(t: f64, state: &str, kind: &str, card: &str, fields: &[String]) -> String {
    let mut l = format!("{}\t{}\t{}\tcard={}", utc(t), col(state), kind, col(card));
    for f in fields {
        l.push('\t');
        l.extend(lillith_core::launch_audit::one_column(f).chars().take(2048));
    }
    l.push('\n');
    l
}

/// Appends an online research trip line to `log` (0600 when created).
/// Fail-closed: no log, or a failed write, is an error the trip engine acts
/// on (a trip whose `PROPOSED` line can't be written never starts).
pub fn record_online(
    log: Option<&Path>,
    state: &str,
    card: &str,
    fields: &[String],
) -> std::io::Result<()> {
    let Some(log) = log else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no audit log path",
        ));
    };
    write_line(log, &online_line(crate::now_s(), state, card, fields))
}

/// Appends a helper-worker line
/// (`<ts>\tWORKER\t<op>\t<reason>\tjob=<id>[\tcard=<id>]`, docs §12) to
/// `log`. Callers fail closed on an error.
pub fn record_worker(
    log: Option<&Path>,
    op: &str,
    reason: &str,
    job: &str,
    card: Option<&str>,
) -> std::io::Result<()> {
    let Some(log) = log else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no audit log path",
        ));
    };
    write_line(
        log,
        &crate::workers::audit_line(crate::now_s(), op, reason, job, card),
    )
}

/// Appends a card line of any Soul Contract `kind`
/// (`<ts>\t<STATE>\t<kind>\tcard=<id>\t<field>\t…`, e.g. the practice
/// skill's `write_skill` card); fail-closed like [`record_online`].
pub fn record_card(
    log: Option<&Path>,
    state: &str,
    kind: &str,
    card: &str,
    fields: &[String],
) -> std::io::Result<()> {
    let Some(log) = log else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no audit log path",
        ));
    };
    write_line(log, &card_line(crate::now_s(), state, kind, card, fields))
}

/// A dream-session card line (§11.1):
/// `<ts>\t<STATE>\tdream_session\tcard=<id>\t<field>\t…`.
pub fn dream_card_line(t: f64, state: &str, card: &str, fields: &[String]) -> String {
    card_line(
        t,
        state,
        lillith_core::soul_contract::DREAM_SESSION_KIND,
        card,
        fields,
    )
}

/// Appends a dream-session card line; fail-closed like [`record_online`].
pub fn record_dream_card(
    log: Option<&Path>,
    state: &str,
    card: &str,
    fields: &[String],
) -> std::io::Result<()> {
    let Some(log) = log else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no audit log path",
        ));
    };
    write_line(log, &dream_card_line(crate::now_s(), state, card, fields))
}

/// A dream-session event line (§11.1):
/// `<ts>\tDREAM\t<op>\t<reason>\tcard=<id>` (`start`, `end`).
pub fn dream_line(t: f64, op: &str, reason: &str, card: &str) -> String {
    format!(
        "{}\tDREAM\t{}\t{}\tcard={}\n",
        utc(t),
        col(op),
        col(reason),
        col(card)
    )
}

/// Appends a dream-session event line; callers fail closed on an error.
pub fn record_dream(log: Option<&Path>, op: &str, reason: &str, card: &str) -> std::io::Result<()> {
    let Some(log) = log else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no audit log path",
        ));
    };
    write_line(log, &dream_line(crate::now_s(), op, reason, card))
}

/// Appends a `LEARN` line to `log` (file 0600 when created). Failures are
/// logged, never fatal.
pub fn record(log: Option<&Path>, op: &str, topic: &str, note_id: &str) {
    append(log, &line(crate::now_s(), op, topic, note_id));
}

fn append(log: Option<&Path>, l: &str) {
    let Some(log) = log else { return };
    if let Err(e) = write_line(log, l) {
        tracing::warn!("learn audit: {e}");
    }
}

/// A swarm line: `<ts>\tSWARM\t<op>\t<field>\t…` (ids, counts and states
/// only; never task text, file contents or commands).
pub fn swarm_line(t: f64, op: &str, fields: &[String]) -> String {
    let mut l = format!("{}\tSWARM\t{}", utc(t), col(op));
    for f in fields {
        l.push('\t');
        l.push_str(&col(f));
    }
    l.push('\n');
    l
}

/// Appends a [`swarm_line`] to `log` (fail closed: callers stop on error).
pub fn record_swarm(log: &Path, op: &str, fields: &[String]) -> std::io::Result<()> {
    write_line(log, &swarm_line(crate::now_s(), op, fields))
}

/// Appends `l` to `log` (created 0600, parents made), synced to disk.
fn write_line(log: &Path, l: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = log.parent() {
        if !d.as_os_str().is_empty() {
            std::fs::create_dir_all(d)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
            }
        }
    }
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(log)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    f.write_all(l.as_bytes())?;
    f.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_and_line_shape() {
        assert_eq!(utc(0.0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(1_792_800_000.0), "2026-10-24T00:00:00Z");
        assert_eq!(
            line(0.0, "write", "rust\tx", "n-1"),
            "1970-01-01T00:00:00Z\tLEARN\twrite\trust x\tnote=n-1\n"
        );
        assert_eq!(
            online_line(
                0.0,
                "PROPOSED",
                "c-1",
                &["pages=5".into(), "a\tb\nc".into()]
            ),
            "1970-01-01T00:00:00Z\tPROPOSED\tonline_research\tcard=c-1\tpages=5\ta b c\n"
        );
        assert_eq!(
            swarm_line(0.0, "task", &["task=g1-1".into(), "state=done\tx".into()]),
            "1970-01-01T00:00:00Z\tSWARM\ttask\ttask=g1-1\tstate=done x\n"
        );
    }
}
