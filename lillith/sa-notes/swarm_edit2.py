
p='crates/lillith-learn/src/swarm/tools.rs'; s=open(p).read()
a='''//!   ([~ClickConfirm~]) must carry [~CommandBatch::click_fingerprint~], a
//!   hash of a fresh nonce, the cwd, the timeout and the exact ordered
//!   command list, and the nonce is single-use ([~BatchLedger~]). Any edit,'''.replace('~',chr(96))
b='''//!   ([~ClickConfirm~]) must carry [~CommandBatch::click_fingerprint~],
//!   taken from SHA-256 over one JSON object (fresh nonce, cwd, timeout and
//!   the exact ordered command list), and the nonce is single-use
//!   ([~BatchLedger~]). Any edit,'''.replace('~',chr(96))
assert a in s; s=s.replace(a,b); open(p,'w').write(s)
