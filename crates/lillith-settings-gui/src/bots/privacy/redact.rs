//! Redaction and spoof-prevention helpers for the Privacy bot (Balam).
//!
//! Logs must never record real or randomized hardware (MAC) addresses in full,
//! and the bot must never spoof a specific other device's MAC address.

use std::sync::OnceLock;

/// Plain-language honesty notice shown on privacy cards and reports.
/// Never claims to make the user anonymous online.
pub const HONESTY_DISCLAIMER: &str = "Hardware (MAC) addresses are only visible on your local network. Websites still see your IP address unless you use Tor or a VPN. Nothing here makes you anonymous online.";

/// Replaces any full hardware (MAC) address in text with a redacted token
/// ([MAC:REDACTED]) so neither real nor randomized addresses appear in logs.
///
/// Covers colon-separated (AA:BB:CC:DD:EE:FF), hyphen-separated
/// (aa-bb-cc-dd-ee-ff), and dot-separated (aabb.ccdd.eeff) forms.
pub fn redact_macs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(len) = match_mac_at(bytes, i) {
            out.push_str("[MAC:REDACTED]");
            i += len;
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Returns true if text contains a literal MAC address anywhere.
pub fn contains_mac(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|i| match_mac_at(bytes, i).is_some())
}

/// Refuses any value that looks like a specific device's MAC address.
/// NetworkManager must only receive symbolic modes (stable, random, yes, permanent).
pub fn reject_specific_mac_spoof(value: &str) -> Result<(), String> {
    let trimmed = value.trim();
    if contains_mac(trimmed) {
        return Err(
            "Refused: spoofing a specific hardware (MAC) address is not allowed.              Use 'stable' (per-network) or 'random' (per-connection) instead."
                .into(),
        );
    }
    Ok(())
}

/// Checks whether a string falsely claims online anonymity (used by QA tests
/// and self-checks on generated UI/card copy).
pub fn claims_online_anonymity(text: &str) -> bool {
    static BAD_PHRASES: OnceLock<Vec<&'static str>> = OnceLock::new();
    let bad = BAD_PHRASES.get_or_init(|| {
        vec![
            "makes you anonymous online",
            "you are now anonymous online",
            "completely anonymous online",
            "100% anonymous",
            "hides your ip address",
            "invisible on the internet",
        ]
    });
    let lower = text.to_ascii_lowercase();
    for phrase in bad {
        if let Some(pos) = lower.find(phrase) {
            let prefix = &lower[..pos];
            let negated = prefix.ends_with("not ")
                || prefix.ends_with("never ")
                || prefix.ends_with("nothing here ")
                || prefix.ends_with("won't ")
                || prefix.ends_with("doesn't ");
            if !negated {
                return true;
            }
        }
    }
    false
}

fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

fn is_boundary_before(bytes: &[u8], i: usize) -> bool {
    i == 0 || !bytes[i - 1].is_ascii_alphanumeric()
}

fn is_boundary_after(bytes: &[u8], end: usize) -> bool {
    end >= bytes.len() || !bytes[end].is_ascii_alphanumeric()
}

fn match_mac_at(bytes: &[u8], i: usize) -> Option<usize> {
    if !is_boundary_before(bytes, i) {
        return None;
    }
    if i + 17 <= bytes.len() {
        let sep = bytes[i + 2];
        if sep == b':' || sep == b'-' {
            let mut ok = true;
            for group in 0..6 {
                let g = i + group * 3;
                if !is_hex(bytes[g]) || !is_hex(bytes[g + 1]) {
                    ok = false;
                    break;
                }
                if group < 5 && bytes[g + 2] != sep {
                    ok = false;
                    break;
                }
            }
            if ok && is_boundary_after(bytes, i + 17) {
                return Some(17);
            }
        }
    }
    if i + 14 <= bytes.len() && bytes[i + 4] == b'.' && bytes[i + 9] == b'.' {
        let ok = (0..4).all(|k| is_hex(bytes[i + k]))
            && (5..9).all(|k| is_hex(bytes[i + k]))
            && (10..14).all(|k| is_hex(bytes[i + k]));
        if ok && is_boundary_after(bytes, i + 14) {
            return Some(14);
        }
    }
    None
}
