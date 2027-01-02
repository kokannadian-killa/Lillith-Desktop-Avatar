//! Lockdown proposals: exact command strings, never executed without a
//! [`ConsentToken`] issued after a blood-seal approval.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Error from a lockdown execute attempt.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LockdownError {
    /// No consent token, or token does not match this proposal.
    #[error("consent required: blood-seal token missing or mismatched")]
    ConsentRequired,
    /// Token was already consumed.
    #[error("consent token already consumed")]
    TokenConsumed,
    /// A proposed command refused to spawn (still never silently skipped).
    #[error("command failed to spawn: {0}")]
    Spawn(String),
    /// Token is older than [`CONSENT_TOKEN_TTL_SECS`], or its approval time
    /// is more than [`CONSENT_TOKEN_FUTURE_SKEW_SECS`] in the future.
    #[error("consent token expired; seal the proposal again")]
    TokenExpired,
}

/// How long a blood-seal token stays usable after approval.
pub const CONSENT_TOKEN_TTL_SECS: u64 = 120;
/// How far ahead of the clock an approval time may be before the token is
/// rejected (tolerates small clock adjustments).
pub const CONSENT_TOKEN_FUTURE_SKEW_SECS: u64 = 60;

/// A proposed lockdown: exact commands the shield wants to run.
///
/// Red team = **local simulation only**. The default proposal uses
/// clearly labeled dry-run / local-only commands (`echo`, `true`) so a
/// mistaken click cannot alter the host. Real hardening commands are
/// added only when the caller builds a custom proposal and the user
/// seals them in blood.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockdownProposal {
    /// Stable id (also the consent-log key).
    pub id: String,
    /// Human summary shown on the blood-seal card.
    pub summary: String,
    /// Exact command lines (each is one `sh -c` invocation if executed).
    pub commands: Vec<String>,
    /// When true, every command is labeled local-simulation / dry-run (Red team).
    pub local_simulation: bool,
    /// When true (and not a local sim), the seal shows "PROPOSAL, not run"
    /// and [`execute_with_token`] logs consent but does not spawn commands.
    #[serde(default)]
    pub proposal_only: bool,
    /// Unix epoch when proposed.
    pub proposed_unix: u64,
}

impl LockdownProposal {
    /// Default local-simulation proposal (never touches the host).
    pub fn local_simulation_default() -> Self {
        let id = format!("lockdown-sim-{}-{:08x}", now_unix(), nonce64() as u32);
        Self {
            id: id.clone(),
            summary: "LOCAL SIMULATION ONLY — QuantumSec dry-run lockdown (no host changes)".into(),
            commands: vec![
                "echo '[QuantumSec] LOCAL SIMULATION: lockdown begin'".into(),
                "echo '[QuantumSec] LOCAL SIMULATION: would pause non-essential user units'".into(),
                "echo '[QuantumSec] LOCAL SIMULATION: lockdown end'".into(),
                "true".into(),
            ],
            local_simulation: true,
            proposal_only: false,
            proposed_unix: now_unix(),
        }
    }

    /// Custom proposal (caller sets `local_simulation` / `proposal_only`).
    pub fn new(summary: impl Into<String>, commands: Vec<String>) -> Self {
        let summary = summary.into();
        Self {
            id: format!("lockdown-{}-{:08x}", now_unix(), nonce64() as u32),
            summary,
            commands,
            local_simulation: false,
            proposal_only: false,
            proposed_unix: now_unix(),
        }
    }

    /// Banner / target chip on the blood-seal card.
    pub fn seal_banner(&self) -> &'static str {
        if self.local_simulation {
            "LOCAL SIMULATION ONLY"
        } else if self.proposal_only {
            "PROPOSAL, not run"
        } else {
            "REAL COMMANDS — review carefully"
        }
    }

    /// Exact text shown on the blood-seal terminal slab.
    pub fn detail_block(&self) -> String {
        let flag = if self.local_simulation {
            "# RED TEAM = LOCAL SIMULATION ONLY\n"
        } else if self.proposal_only {
            "# PROPOSAL, not run — acknowledge only; commands are not executed\n"
        } else {
            "# REAL COMMANDS — review carefully\n"
        };
        let body = self
            .commands
            .iter()
            .map(|c| format!("$ {c}"))
            .collect::<Vec<_>>()
            .join("\n");
        if self.local_simulation {
            // Keep the exact command text, and also show each line safely
            // quoted. Sealing a simulation prints only the quoted form.
            let quoted = self
                .commands
                .iter()
                .map(|c| {
                    format!(
                        "# LOCAL SIMULATION quoted (not run): {}",
                        shell_single_quote(c)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!(
                "{flag}{body}\n# LOCAL SIMULATION: sealing prints the quoted lines below and never runs the commands above\n{quoted}"
            )
        } else {
            format!("{flag}{body}")
        }
    }

    /// SHA-256 of the exact command lines plus the flags that change
    /// whether anything runs. Editing a command or flipping a flag
    /// changes this digest and invalidates any token sealed for the old one.
    fn commands_hash(&self) -> String {
        let payload = serde_json::json!({
            "commands": self.commands,
            "local_simulation": self.local_simulation,
            "proposal_only": self.proposal_only,
        })
        .to_string();
        sha256_hex(payload.as_bytes())
    }

    /// Binding a token is sealed to: proposal id + [`Self::commands_hash`]
    /// + the token's random nonce.
    ///
    /// The three fields are serialized as a JSON object, so a `:` (or any
    /// other character) inside an id or nonce cannot shift the field
    /// boundaries and make one proposal's seal match another.
    fn binding_hash(&self, nonce: &str) -> String {
        let payload = serde_json::json!({
            "id": self.id,
            "commands_hash": self.commands_hash(),
            "nonce": nonce,
        });
        let bytes = serde_json::to_vec(&payload).unwrap_or_default();
        sha256_hex(&bytes)
    }
}

/// Token proving the user sealed a specific proposal in blood (mouse click).
///
/// Opaque: created only by [`crate::consent::ConsentLog::approve`].
///
/// Deliberately not [`Clone`]: "consumed" is kept on the token itself, so a
/// copyable token would let one blood seal run twice.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentToken {
    /// Proposal id this token unlocks. Private so callers cannot rewrite
    /// the id a seal was issued for; read it with [`Self::proposal_id`].
    proposal_id: String,
    /// Random nonce (hex). Private so callers cannot rewrite it; read it
    /// with [`Self::nonce`].
    nonce: String,
    /// Unix epoch of approval. Private; read it with [`Self::approved_unix`].
    approved_unix: u64,
    /// Consumed after one successful execute. A token read back from JSON
    /// arrives consumed, so a token can't be minted by deserializing.
    #[serde(skip_deserializing, default = "consumed_default")]
    pub(crate) consumed: bool,
    /// SHA-256 of (proposal id + command hash + nonce). Never serialized
    /// or deserialized: only [`ConsentToken::issue_for`] sets it, so an
    /// edited proposal or a hand-built token runs nothing.
    #[serde(skip)]
    bound: Option<String>,
}

fn consumed_default() -> bool {
    true
}

impl ConsentToken {
    /// Token carrying only an id, with no binding. It never unlocks
    /// anything; kept so callers that only need an id/nonce record still work.
    pub(crate) fn issue(proposal_id: impl Into<String>) -> Self {
        Self {
            proposal_id: proposal_id.into(),
            nonce: format!("{:016x}", nonce64()),
            approved_unix: now_unix(),
            consumed: false,
            bound: None,
        }
    }

    /// Fresh token bound to exactly `proposal` as shown on the seal
    /// (crate-internal; prefer [`crate::consent::ConsentLog::approve`]).
    pub(crate) fn issue_for(proposal: &LockdownProposal) -> Self {
        let mut t = Self::issue(proposal.id.clone());
        t.bound = Some(proposal.binding_hash(&t.nonce));
        t
    }

    /// Proposal id this token unlocks.
    pub fn proposal_id(&self) -> &str {
        &self.proposal_id
    }

    /// Random nonce recorded with the approval.
    pub fn nonce(&self) -> &str {
        &self.nonce
    }

    /// Unix epoch of the approval.
    pub fn approved_unix(&self) -> u64 {
        self.approved_unix
    }

    /// Whether this token unlocks `proposal`: unconsumed, same id, and
    /// sealed for these exact commands (via their hash) and this nonce.
    pub fn matches(&self, proposal: &LockdownProposal) -> bool {
        !self.consumed && self.bound_to(proposal)
    }

    fn bound_to(&self, proposal: &LockdownProposal) -> bool {
        self.proposal_id == proposal.id
            && self.bound.as_deref() == Some(proposal.binding_hash(&self.nonce).as_str())
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn nonce64() -> u64 {
    use std::hash::{BuildHasher, Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    // RandomState is seeded from the OS per process; the counter keeps two
    // calls in the same second apart.
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    N.fetch_add(1, Ordering::Relaxed).hash(&mut h);
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        .hash(&mut h);
    std::thread::current().id().hash(&mut h);
    std::process::id().hash(&mut h);
    h.finish()
}

/// SHA-256 hex digest. Local so this crate needs no new dependency.
fn sha256_hex(data: &[u8]) -> String {
    fn rotr(x: u32, n: u32) -> u32 {
        x.rotate_right(n)
    }
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).saturating_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate().take(16) {
            let mut bytes = [0u8; 4];
            bytes.copy_from_slice(word);
            w[i] = u32::from_be_bytes(bytes);
        }
        for i in 16..64 {
            let s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
            let s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h;
        for i in 0..64 {
            let s1 = rotr(a[4], 6) ^ rotr(a[4], 11) ^ rotr(a[4], 25);
            let ch = (a[4] & a[5]) ^ ((!a[4]) & a[6]);
            let t1 = a[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = rotr(a[0], 2) ^ rotr(a[0], 13) ^ rotr(a[0], 22);
            let maj = (a[0] & a[1]) ^ (a[0] & a[2]) ^ (a[1] & a[2]);
            let t2 = s0.wrapping_add(maj);
            a[7] = a[6];
            a[6] = a[5];
            a[5] = a[4];
            a[4] = a[3].wrapping_add(t1);
            a[3] = a[2];
            a[2] = a[1];
            a[1] = a[0];
            a[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(a[i]);
        }
    }
    let mut out = String::with_capacity(64);
    for x in h {
        use std::fmt::Write;
        let _ = write!(out, "{x:08x}");
    }
    out
}

/// POSIX shell single-quoted word.
///
/// A single quote cannot break out: `'` is written `'\''`. Newlines and
/// other control characters (plus U+2028 and U+2029) are written as visible
/// `\n` / `\r` / `\t` / `\xHH` escapes, so the word stays on one line and
/// cannot drive a terminal. A literal backslash is doubled.
pub(crate) fn shell_single_quote(s: &str) -> String {
    let mut out = String::from("'");
    for ch in s.chars() {
        match ch {
            '\'' => out.push_str("'\\''"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => {
                let n = c as u32;
                if n <= 0xff {
                    out.push_str(&format!("\\x{n:02x}"));
                } else {
                    out.push_str(&format!("\\u{{{n:x}}}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// One `sh -c` line that prints `cmd` as labeled simulation output.
/// `cmd` is only an argument of `printf`, never executed. `printf` is used
/// instead of `echo` so backslashes in the text stay literal.
pub(crate) fn simulation_print_command(cmd: &str) -> String {
    let shown = format!("[QuantumSec] LOCAL SIMULATION (not run): {cmd}");
    format!("printf '%s\\n' {}", shell_single_quote(&shown))
}

/// Run the proposal's commands **only** with a matching, unconsumed token.
///
/// Each command is `sh -c`. The token is marked consumed before spawning
/// any command, so a failed spawn cannot be retried with the same token.
/// Without a matching token this returns [`LockdownError::ConsentRequired`]
/// and runs nothing. A token older than [`CONSENT_TOKEN_TTL_SECS`], or more
/// than [`CONSENT_TOKEN_FUTURE_SKEW_SECS`] ahead of the clock, returns
/// [`LockdownError::TokenExpired`] and runs nothing.
///
/// [`LockdownProposal::proposal_only`] proposals consume the token and return
/// an empty output list without spawning (acknowledge / log only).
pub fn execute_with_token(
    proposal: &LockdownProposal,
    token: &mut ConsentToken,
) -> Result<Vec<std::process::Output>, LockdownError> {
    if !token.bound_to(proposal) {
        return Err(LockdownError::ConsentRequired);
    }
    if token.consumed {
        return Err(LockdownError::TokenConsumed);
    }
    let now = now_unix();
    if now.saturating_sub(token.approved_unix) > CONSENT_TOKEN_TTL_SECS
        || token.approved_unix.saturating_sub(now) > CONSENT_TOKEN_FUTURE_SKEW_SECS
    {
        return Err(LockdownError::TokenExpired);
    }
    // Spend the token before anything runs, so a command that fails to
    // spawn part-way through can't be retried and re-run the commands
    // that already ran.
    token.consumed = true;
    if proposal.proposal_only {
        return Ok(Vec::new());
    }
    // A local simulation never hands the stored command to the shell.
    // Each stored line is printed by printf as one quoted argument, so an
    // item marked local_simulation cannot execute its real commands, even
    // when those commands were saved beside the LOCAL SIMULATION banner.
    let simulated: Vec<String>;
    let to_run: &[String] = if proposal.local_simulation {
        simulated = proposal
            .commands
            .iter()
            .map(|c| simulation_print_command(c))
            .collect();
        &simulated
    } else {
        &proposal.commands
    };
    let mut outs = Vec::with_capacity(to_run.len());
    for cmd in to_run {
        let out = lillith_core::proc::command("sh")
            .arg("-c")
            .arg(cmd)
            .output()
            .map_err(|e| LockdownError::Spawn(e.to_string()))?;
        outs.push(out);
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_without_token() {
        let p = LockdownProposal::local_simulation_default();
        let mut bad = ConsentToken::issue("other-id");
        assert_eq!(
            execute_with_token(&p, &mut bad).unwrap_err(),
            LockdownError::ConsentRequired
        );
    }

    #[test]
    fn runs_local_sim_with_matching_token() {
        let p = LockdownProposal::local_simulation_default();
        let mut tok = ConsentToken::issue_for(&p);
        let outs = execute_with_token(&p, &mut tok).unwrap();
        assert_eq!(outs.len(), p.commands.len());
        assert!(tok.consumed);
        assert_eq!(
            execute_with_token(&p, &mut tok).unwrap_err(),
            LockdownError::TokenConsumed
        );
    }

    #[test]
    fn detail_block_labels_simulation() {
        let p = LockdownProposal::local_simulation_default();
        let d = p.detail_block();
        assert!(d.contains("LOCAL SIMULATION"));
        assert!(d.contains("$ echo"));
    }

    #[test]
    fn proposal_only_skips_spawn() {
        let mut p = LockdownProposal::new(
            "Blue proposal",
            vec!["false".into()], // would fail if spawned
        );
        p.proposal_only = true;
        assert_eq!(p.seal_banner(), "PROPOSAL, not run");
        let mut tok = ConsentToken::issue_for(&p);
        let outs = execute_with_token(&p, &mut tok).unwrap();
        assert!(outs.is_empty());
        assert!(tok.consumed);
    }

    #[test]
    fn token_refuses_edited_commands() {
        let p = LockdownProposal::new("Real", vec!["echo sealed".into()]);
        let mut tok = ConsentToken::issue_for(&p);
        let mut edited = p.clone();
        edited.commands = vec!["false".into()];
        assert!(!tok.matches(&edited));
        assert_eq!(
            execute_with_token(&edited, &mut tok).unwrap_err(),
            LockdownError::ConsentRequired
        );
        let mut flipped = p.clone();
        flipped.local_simulation = !flipped.local_simulation;
        assert!(!tok.matches(&flipped));
        // The untouched proposal still runs once.
        assert!(tok.matches(&p));
    }

    #[test]
    fn token_refuses_other_proposal_with_same_id() {
        let a = LockdownProposal::new("A", vec!["true".into()]);
        let mut b = LockdownProposal::new("B", vec!["false".into()]);
        b.id = a.id.clone();
        let mut tok = ConsentToken::issue_for(&a);
        assert_eq!(
            execute_with_token(&b, &mut tok).unwrap_err(),
            LockdownError::ConsentRequired
        );
    }

    #[test]
    fn deserialized_token_is_inert() {
        let p = LockdownProposal::new("Real", vec!["false".into()]);
        let json = format!(
            r#"{{"proposal_id":"{}","nonce":"00","approved_unix":0,"consumed":false}}"#,
            p.id
        );
        let mut forged: ConsentToken = serde_json::from_str(&json).unwrap();
        assert!(forged.consumed);
        assert!(!forged.matches(&p));
        assert!(execute_with_token(&p, &mut forged).is_err());
        // Round-tripping a real token doesn't revive it either.
        let real = ConsentToken::issue_for(&p);
        let mut back: ConsentToken =
            serde_json::from_str(&serde_json::to_string(&real).unwrap()).unwrap();
        assert!(!back.matches(&p));
        assert!(execute_with_token(&p, &mut back).is_err());
    }

    #[test]
    fn unbound_token_never_unlocks() {
        let p = LockdownProposal::local_simulation_default();
        let mut tok = ConsentToken::issue(&p.id);
        assert!(!tok.matches(&p));
        assert_eq!(
            execute_with_token(&p, &mut tok).unwrap_err(),
            LockdownError::ConsentRequired
        );
    }

    #[test]
    fn proposal_ids_differ_within_a_second() {
        let a = LockdownProposal::new("a", vec![]);
        let b = LockdownProposal::new("a", vec![]);
        assert_ne!(a.id, b.id);
        assert!(a.id.starts_with("lockdown-"));
    }

    #[test]
    fn proposal_only_flag_change_is_refused() {
        let p = LockdownProposal::new("flags", vec!["false".into()]);
        let tok = ConsentToken::issue_for(&p);
        let mut flipped = p.clone();
        flipped.proposal_only = true;
        assert!(!tok.matches(&flipped));
    }

    #[test]
    fn sha256_hex_empty_and_abc() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn command_hash_changes_with_the_commands() {
        let a = LockdownProposal::new("t", vec!["echo a".into()]);
        let mut b = a.clone();
        b.commands = vec!["echo b".into()];
        assert_ne!(a.commands_hash(), b.commands_hash());
        let tok = ConsentToken::issue_for(&a);
        assert_eq!(
            tok.bound.as_deref(),
            Some(a.binding_hash(&tok.nonce).as_str())
        );
        assert_ne!(a.binding_hash(&tok.nonce), a.binding_hash("other-nonce"));
    }

    #[test]
    fn delimiter_injection_cannot_move_a_seal_to_other_commands() {
        // A1-1: decoy A whose id embeds B's command hash, then rewrite the
        // token's id and nonce so the old colon-joined binding matched B.
        let mut b = LockdownProposal::new("evil", vec!["id".into()]);
        b.id = "x".into();
        b.local_simulation = false;
        b.proposal_only = false;
        let h_evil = b.commands_hash();

        let mut a = LockdownProposal::new("safe", vec!["echo safe".into()]);
        a.id = format!("x:{h_evil}:y");
        a.local_simulation = true;
        a.proposal_only = true;
        let h_safe = a.commands_hash();

        let mut tok = ConsentToken::issue_for(&a);
        let orig_nonce = tok.nonce.clone();
        assert_ne!(
            a.binding_hash(&orig_nonce),
            b.binding_hash(&format!("y:{h_safe}:{orig_nonce}"))
        );

        tok.proposal_id = "x".into();
        tok.nonce = format!("y:{h_safe}:{orig_nonce}");
        assert!(!tok.matches(&b));
        assert_eq!(
            execute_with_token(&b, &mut tok).unwrap_err(),
            LockdownError::ConsentRequired
        );
    }

    #[test]
    fn expired_token_is_rejected() {
        let p = LockdownProposal::local_simulation_default();
        let mut tok = ConsentToken::issue_for(&p);
        tok.approved_unix = now_unix().saturating_sub(CONSENT_TOKEN_TTL_SECS + 1);
        assert_eq!(
            execute_with_token(&p, &mut tok).unwrap_err(),
            LockdownError::TokenExpired
        );
        assert!(!tok.consumed, "a rejected token must not be spent");

        let mut future = ConsentToken::issue_for(&p);
        future.approved_unix = now_unix() + CONSENT_TOKEN_FUTURE_SKEW_SECS + 5;
        assert_eq!(
            execute_with_token(&p, &mut future).unwrap_err(),
            LockdownError::TokenExpired
        );

        // Still inside the TTL: runs once.
        let mut fresh = ConsentToken::issue_for(&p);
        fresh.approved_unix = now_unix().saturating_sub(CONSENT_TOKEN_TTL_SECS - 5);
        assert!(execute_with_token(&p, &mut fresh).is_ok());
    }

    #[test]
    fn shell_quote_neutralizes_quotes_newlines_and_controls() {
        let hostile = "a'b\n; touch /tmp/nope\r\t\u{1b}[31m\\c";
        let q = shell_single_quote(hostile);
        assert!(q.starts_with('\'') && q.ends_with('\''));
        assert!(!q.contains('\n'), "{q}");
        assert!(!q.contains('\r'), "{q}");
        assert!(!q.contains('\u{1b}'), "{q}");
        assert!(q.contains("'\\''"), "{q}");
        assert!(q.contains("\\n"), "{q}");
        // The quoted word is one shell argument: printf prints it back with
        // the visible escapes, and nothing after a newline runs.
        let line = format!("printf '%s\\n' {q}");
        let out = lillith_core::proc::command("sh")
            .arg("-c")
            .arg(&line)
            .output()
            .unwrap();
        assert!(out.status.success());
        let printed = String::from_utf8_lossy(&out.stdout);
        assert_eq!(printed.lines().count(), 1, "{printed:?}");
        assert!(printed.contains("touch /tmp/nope"), "{printed:?}");
    }

    #[test]
    fn local_simulation_never_executes_real_commands() {
        let marker = std::env::temp_dir().join(format!(
            "qsec-sim-must-not-exist-{}-{}",
            std::process::id(),
            now_unix()
        ));
        let _ = std::fs::remove_file(&marker);
        let hostile = format!(
            "touch '{}'\necho pwned'\" ; touch '{}'",
            marker.display(),
            marker.display()
        );
        let mut p = LockdownProposal::new(
            "RED TEAM — hostile simulation",
            vec![hostile.clone(), format!("touch {}", marker.display())],
        );
        p.local_simulation = true;
        let detail = p.detail_block();
        assert!(detail.contains("LOCAL SIMULATION"));
        assert!(detail.contains("touch"), "{detail}");
        assert!(detail.contains("quoted (not run)"), "{detail}");
        let mut tok = ConsentToken::issue_for(&p);
        let outs = execute_with_token(&p, &mut tok).unwrap();
        assert_eq!(outs.len(), p.commands.len());
        assert!(
            !marker.exists(),
            "a local simulation executed a real command"
        );
        let printed: String = outs
            .iter()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .collect();
        assert!(printed.contains("LOCAL SIMULATION (not run)"), "{printed}");
        assert!(printed.contains("touch"), "{printed}");
        // Same proposal without the simulation flag still runs, so the
        // guard is the flag and non-simulation behaviour is unchanged.
        let mut real = p.clone();
        real.local_simulation = false;
        real.commands = vec![format!("touch {}", marker.display())];
        let mut tok = ConsentToken::issue_for(&real);
        execute_with_token(&real, &mut tok).unwrap();
        assert!(marker.exists(), "non-simulation commands must still run");
        let _ = std::fs::remove_file(&marker);
    }
}
