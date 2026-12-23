Milestone **M0** from `docs/PLAN.md`: a pure-Rust Cargo workspace (resolver 3, Rust 1.85) for the Lillith desktop companion. Every crate compiles. The crates are mostly stubs with module docs and TODO(Mx) markers, plus a few real pieces backed by unit tests.

## Layout
| Path | Will hold |
|---|---|
| `crates/lillith-core` | Pure logic: Event/Command types, moods + mischief meter, spring-damper physics (README-SP defaults), `rules.toml` loader, config, reaction state machine |
| `crates/lillith-anim` | Atlas/manifest loader, clip player, `aether_animator` gestures, particles (tiny-skia, image) |
| `crates/lillith-overlay` | Layer-shell overlay on KDE Plasma 6 Wayland (sctk, feature `wayland`) and a winit/softbuffer X11 fallback (feature `x11`). Also the alpha-mask input region / hit-test, speech bubbles (cosmic-text) and portals (ashpd) |
| `crates/lillith-sense` | Event bus plus monitors: sysinfo CPU/RAM with hysteresis; zbus for UPower, NetworkManager, UDisks2, Notifications and ScreenSaver; inotify; the KWin bridge receiver. Optional: bluer, libpulse, systemd journal, wl-clipboard-rs, x11rb |
| `crates/lillith-mind` | rusqlite memory (same schema as `lillith_memory_sqlite.py`), Ollama / llama-server client (reqwest), read-only tools with approval gating |
| `crates/lillith-voice` | TTS chain (piper → espeak-ng → spd-say), push-to-talk STT (whisper.cpp), rodio SFX (feature `audio`) |
| `crates/lillith-panel` | egui window with Chat, Settings, Poses and Events (injector) tabs |
| `crates/lillith-tray` | ksni tray menu |
| `apps/lillith` | Main binary with `--backend x11 --no-tray --no-voice --no-llm` and the `event <name>`, `rules` and `panel` subcommands |
| `tools/slice-sheets` | Offline asset pipeline (stub) |
| `kwin/lillith-bridge` | KWin script that sends window events and the cursor position to `org.lillith.Bridge` |
| `assets/rules.toml` | 57 event → pose/gesture/line/mood/SFX rules plus the key map (FEATURES.md §4) |
| `docs/` | PLAN.md, FEATURES.md |

No art binaries are committed. `.gitattributes` routes `assets/**` images, video and audio through Git LFS for later.

## Checks
- `cargo fmt --check`: clean
- `cargo clippy --workspace --all-targets -D warnings`: clean, both with default features and with `--all-features`
- `cargo test --workspace`: 19 tests pass, including checks that every pose in `rules.toml` exists in the art, that every gesture is known, and that every KWin window category has a rule
