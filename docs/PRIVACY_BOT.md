# Privacy Bot — **Balam** (`BotKind::Privacy`)

Balam is Lillith's dedicated local privacy helper bot in **Settings ▸ Bots** (`lillith-settings --tab bots --step Balam`). It protects **your own machine only**, runs 100% locally with no downloads or telemetry, and keeps its system access isolated behind `PrivacyCapability` so no other bot or ordinary swarm worker can invoke it.

> **Honesty notice:** Hardware (MAC) addresses are only visible on your local network. Websites still see your IP address unless you use Tor or a VPN. Nothing here makes you anonymous online.

## Jobs

Every job starts with a read-only check of the current state, then an exact preview showing every setting's **old value → new value**, followed by a **mouse-click-only** Soul Contract card. Every setting change writes a crash-safe backup journal before touching anything, with one-click undo (including recovery if interrupted partway through).

### 1. Hardware Address (MAC) Randomization
- **Garuda / Arch Linux (NetworkManager via `nmcli`):**
  - Detects NetworkManager automatically; reports `iwd` and `systemd-networkd` as unsupported rather than applying fragile partial edits.
  - Per-connection Wi-Fi and Ethernet MAC randomization: **`stable`** (same random MAC per network — recommended default) or **`random`** (new MAC every connection). Refuses spoofing a specific device's MAC address.
  - Optional Wi-Fi scan MAC randomization (`/etc/NetworkManager/conf.d/90-lillith-privacy.conf`, installed via `pkexec` admin prompt; no password stored).
  - Optional DHCP hostname suppression (`ipv4.dhcp-send-hostname=no`, `ipv6.dhcp-send-hostname=no`) and IPv6 temporary privacy addresses (`ipv6.ip6-privacy=2`).
  - Card warnings note the brief disconnect and that MAC-filtered networks or captive portals may require signing in again.
  - **Automatic reconnect rollback:** if an active connection does not return to `activated` within the timeout, Balam automatically restores all previous settings from the backup journal.
  - All logs redact real and randomized MAC addresses (`[MAC:REDACTED]`).
- **Windows:** Per-connection MAC randomization via NetworkManager is marked **unavailable**.

### 2. Digital Footprint Cleanup & File Metadata Cleaner
- **Footprint inventory (read-only with sizes, per-item selection):**
  - Linux/Garuda: recent-file lists (`recently-used.xbel`, KDE `RecentDocuments`), thumbnail cache, KDE Klipper clipboard history, shell history (`fish`, `bash`, `zsh`), user temp files, and safe app/browser disk caches (never profiles or passwords).
  - Windows: Windows Recent items and user Temp folder; Linux/KDE-only items are marked unavailable.
- **Strict off-limits protection:** refuses Lillith's config, memory, data dir, `audit.log`, `deletions.log`, cross-process stop barrier files (`$XDG_RUNTIME_DIR/lillith/stop`), local `*.gguf` models, Soul Contract, browser password stores/profiles, personal Documents/Desktop/Pictures/Videos/Music/Projects folders, and system security/audit logs (`/var/log`, `journald`).
- **Signed-list deletion:** always uses Lillith's existing `DeletionManifest` + `SoulContract::sign_deletion` (`deletion_contract_popup`). Clearing history (shell, clipboard, recent files) is **permanent** and requires **both** the exact typed phrase (`DELETE <n> ITEMS`) **and** a mouse click.
- **File Metadata Cleaner (Linux & Windows):** pure-Rust cleaner for JPEG (strips EXIF/GPS/XMP/IPTC/COM) and PNG (strips `tEXt`/`iTXt`/`zTXt`/`eXIf`/`tIME`). Always writes a **new cleaned copy** and leaves the original untouched. Reports missing `exiftool` cleanly for other file types.

### 3. Anti-Fingerprinting & Desktop Telemetry
- **Browsers (Linux & Windows):** detects Firefox-family (Firefox, LibreWolf, Waterfox, Zen) and Chromium-family (Chromium, Brave, Vivaldi, Chrome) profiles.
  - Manages Firefox-family settings cleanly via a fenced block in `user.js` with full backup & one-click undo:
    - **Blend-In (Recommended):** tracking protection, social tracking protection, WebRTC local-IP leak limits, HTTPS-Only mode.
    - **Strict (Opt-in):** adds `privacy.resistFingerprinting` with clear warnings (UTC time zone, window letterboxing, possible canvas or video call breakage) and an accurate note that unusual tweaks can make a browser stand out more.
  - Chromium-family browsers are detected and reported without patching binary `Preferences` files.
- **Desktop telemetry:** on Garuda/KDE Plasma, offers to set `FeedbackLevel=0` in `~/.config/PlasmaUserFeedback` with backup & undo. Marked unavailable on Windows.
