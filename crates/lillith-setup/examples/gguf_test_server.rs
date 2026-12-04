//! Standalone fake model host for Java/Kotlin/shell tests (and `adb reverse`
//! on a device). Loopback only. Prints one JSON line then serves until killed:
//!
//! ```text
//! cargo run -q -p lillith-setup --example gguf_test_server -- [size_bytes] [--drop-next K@N] [--no-ranges]
//! {"port":41234,"size":300000,"sha256":"..","good":"/model.gguf","corrupt":"/corrupt.gguf",
//!  "not_gguf":"/notgguf.gguf","huge":"/huge.gguf","redirect":"/redirect","redirect_offsite":"/redirect-offsite"}
//! ```
//! `--drop-next K@N` drops the first K body requests after N bytes each.
#[path = "../tests/support/gguf_server.rs"]
mod gguf_server;

use gguf_server::*;

fn main() {
    let mut size = 1_000_000usize;
    let mut drop: Option<(usize, u64)> = None;
    let mut ranges = true;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--no-ranges" => ranges = false,
            "--drop-next" => {
                let v = it.next().expect("--drop-next K@N");
                let (k, n) = v.split_once('@').expect("K@N");
                drop = Some((k.parse().unwrap(), n.parse().unwrap()));
            }
            n => size = n.parse().expect("size in bytes"),
        }
    }
    let s = GgufServer::start(size);
    s.set_ranges(ranges);
    if let Some((k, n)) = drop {
        s.drop_next(k, n);
    }
    println!(
        "{{\"port\":{},\"size\":{},\"sha256\":\"{}\",\"good\":\"{PATH_GOOD}\",\"corrupt\":\"{PATH_CORRUPT}\",\"not_gguf\":\"{PATH_NOT_GGUF}\",\"huge\":\"{PATH_HUGE}\",\"redirect\":\"{PATH_REDIRECT}\",\"redirect_offsite\":\"{PATH_REDIRECT_OFFSITE}\"}}",
        s.port(),
        s.len(),
        s.sha256()
    );
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
