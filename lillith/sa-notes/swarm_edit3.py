
p='crates/lillith-learn/src/swarm/tools.rs'; s=open(p).read()
a='''    let cwd_hex: String = cwd
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();'''
b='''    let cwd_hex = cwd
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(String::new(), |mut acc, b| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{b:02x}");
            acc
        });'''
assert a in s; s=s.replace(a,b); open(p,'w').write(s)
