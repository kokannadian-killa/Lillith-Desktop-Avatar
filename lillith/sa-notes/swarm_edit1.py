
p='tools.rs'; s=open(p).read()
old_start=s.index('/// The click binding of a batch: nonce, cwd, timeout and the exact ordered')
old_end=s.index('fn fresh_nonce() -> u64 {')
new='''/// The full binding of a batch: SHA-256 of one JSON object holding the
/// batch kind, the nonce, the cwd, the timeout and the exact ordered command
/// list (a JSON array). JSON framing means no quote, comma, newline or other
/// character inside a command (or the cwd) can shift a field boundary and
/// make two different lists hash alike (the QSec A1 lesson). The cwd goes in
/// as hex of its raw OS bytes, so non-UTF-8 paths cannot collide either.
fn batch_binding(nonce: u64, cwd: &Path, timeout_s: u64, commands: &[String]) -> [u8; 32] {
    let cwd_hex: String = cwd
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let payload = serde_json::json!({
        "kind": BATCH_KIND,
        "nonce": format!("{nonce:016x}"),
        "cwd_hex": cwd_hex,
        "timeout_s": timeout_s,
        "commands": commands,
    });
    crate::sha256::sha256(&serde_json::to_vec(&payload).unwrap_or_default())
}

/// The value a Yes click must carry for this exact batch: the first 64 bits
/// of [BACKbatch_bindingBACK] (the shared BACKClickConfirmBACK carries a BACKu64BACK). The
/// nonce is fresh per batch and single-use ([BACKBatchLedgerBACK]), and
/// [BACKrun_batchBACK] also re-checks the full 256-bit binding.
pub fn batch_fingerprint(nonce: u64, cwd: &Path, timeout_s: u64, commands: &[String]) -> u64 {
    let d = batch_binding(nonce, cwd, timeout_s, commands);
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[..8]);
    u64::from_be_bytes(b)
}

'''.replace('BACK', chr(96))
s=s[:old_start]+new+s[old_end:]
def rep(a,b):
    global s
    assert a in s, a[:60]
    s=s.replace(a,b)
rep('''pub struct CommandBatch {
    nonce: u64,
    cwd: PathBuf,
    timeout_s: u64,
    commands: Vec<String>,
}''','''pub struct CommandBatch {
    nonce: u64,
    cwd: PathBuf,
    timeout_s: u64,
    commands: Vec<String>,
    /// Full binding of the fields above, set only in the constructor;
    /// private and never serialized.
    bound: [u8; 32],
}''')
rep('''        ChangePlan::build(reqs, None, None)?;
        Ok(Self {
            nonce: fresh_nonce(),
            cwd: sb.root().to_path_buf(),
            timeout_s,
            commands,
        })''','''        ChangePlan::build(reqs, None, None)?;
        let nonce = fresh_nonce();
        let cwd = sb.root().to_path_buf();
        let bound = batch_binding(nonce, &cwd, timeout_s, &commands);
        Ok(Self {
            nonce,
            cwd,
            timeout_s,
            commands,
            bound,
        })''')
rep('''    /// The value a Yes click on this card must carry.
    pub fn click_fingerprint(&self) -> u64 {''','''    /// Whether the batch still matches the binding it was built with.
    fn intact(&self) -> bool {
        self.bound == batch_binding(self.nonce, &self.cwd, self.timeout_s, &self.commands)
    }

    /// The value a Yes click on this card must carry.
    pub fn click_fingerprint(&self) -> u64 {''')
rep('''    if click.shown() != batch.click_fingerprint() {''','''    if !batch.intact() || click.shown() != batch.click_fingerprint() {''')
open(p,'w').write(s)
t='tests.rs'; s=open(t).read()
rep('''    assert_ne!(f(7, &["a b", "c"]), f(7, &["a", "b c"]), "no join collisions");''','''    assert_ne!(f(7, &["a b", "c"]), f(7, &["a", "b c"]), "no join collisions");
    // JSON framing: quotes, commas, brackets or newlines inside a command
    // cannot fake a field or element boundary.
    assert_ne!(f(7, &["a\\",\\"b"]), f(7, &["a", "b"]), "quote injection");
    assert_ne!(f(7, &["a\\nb"]), f(7, &["a", "b"]), "newline injection");
    assert_ne!(f(7, &["a]", "[b"]), f(7, &["a", "b"]), "bracket injection");
    assert_ne!(f(7, &[""]), f(7, &[]), "empty command is not no command");''')
open(t,'w').write(s)
