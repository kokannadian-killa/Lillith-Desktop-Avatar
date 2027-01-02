use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=LILLITH_BUILD_SHA");
    let sha = std::env::var("LILLITH_BUILD_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            Command::new("git")
                .args(["rev-parse", "--short=7", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=LILLITH_BUILD_SHA={sha}");
    // Commit time (UTC) lets a newer installed build discard an older cached release.
    let date = if sha.len() >= 7 && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Command::new("git")
            .env("TZ", "UTC")
            .args([
                "show",
                "-s",
                "--date=format-local:%Y-%m-%dT%H:%M:%SZ",
                "--format=%cd",
                &sha,
                "--",
            ])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };
    println!("cargo:rustc-env=LILLITH_BUILD_DATE={date}");
}
