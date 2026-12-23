# Lillith Capabilities

Auto-generated from `aether.capabilities`. Do not edit by hand.

**Total tools:** 60 main+anon + 5 infra

## Tools

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `file_organizer` | risky | main | Probe | Scans a directory and organizes files into categorized sub-folders by file type. Can generate reports and remove empty directories. |
| `screenshot_analyzer` | safe | main | See | Captures the screen or a region, then uses a vision-capable local LLM (LLaVA, Moondream, etc.) to analyze and describe the content. |
| `system_monitor` | risky | main | Probe | Monitors CPU, RAM, disk, network, and processes. Can terminate processes after user confirmation. |
| `productivity` | risky | main | Probe | Manages tasks, sets focus timers (Pomodoro), reads/writes the clipboard, and can launch applications. |
| `web_scraper` | risky | main | Probe | Fetches web pages, extracts content (text, links, tables), and can summarize pages using the local LLM. Always asks for confirmation before accessing the network. |
| `ghost_scout` | risky | anon | Probe | Anonymous web recon — fetches target pages through Tor |
| `shadow_search` | risky | anon | Probe | Anonymous DuckDuckGo search via Tor |
| `phantom_scraper` | risky | anon | Probe | Extracts clean text from web pages anonymously |
| `null_trace` | danger | anon | Probe | Wipes temp files, caches, and browser artifacts |
| `vault_keeper` | risky | anon | Probe | Secure file operations — encrypt, move, organize |
| `data_miner` | risky | anon | Probe | Extracts structured data (JSON/CSV) from web endpoints |
| `cipher_agent` | risky | anon | Probe | Encrypts/decrypts files using Fernet symmetric encryption |
| `log_hunter` | safe | anon | Probe | Searches system logs for patterns and anomalies |
| `process_watcher` | risky | anon | Probe | Monitors and reports on running processes |
| `port_scanner` | risky | anon | Probe | Scans ports on a target host (local network only) |
| `dns_probe` | risky | anon | Probe | DNS resolution and reverse lookup via Tor-safe methods |
| `tor_circuit` | risky | anon | Network | Manages Tor circuits and verifies exit node anonymity |
| `sys_auditor` | danger | anon | Security | Audits system configuration for security issues |
| `file_indexer` | risky | anon | Probe | Recursively indexes directories and finds large files |
| `dupe_hunter` | risky | anon | Probe | Finds duplicate files by content hash |
| `mem_sweeper` | danger | anon | Probe | Clears RAM caches and reports memory pressure |
| `cron_watcher` | risky | anon | Probe | Lists and monitors cron jobs and systemd timers |
| `pkg_auditor` | risky | anon | Probe | Checks installed packages for known vulnerabilities |
| `env_scanner` | danger | anon | Security | Scans environment variables for exposed secrets/keys |
| `ssh_key_bot` | danger | anon | Security | Manages and audits SSH keys and known_hosts |
| `net_traffic` | risky | anon | Network | Monitors network connections and bandwidth |
| `torrent_bot` | risky | anon | Probe | Manages torrent searches via anonymous channels |
| `pastebin_bot` | risky | anon | Probe | Fetches and parses public pastes for intelligence |
| `whois_bot` | risky | anon | Probe | WHOIS lookups via Tor |
| `ip_geo` | risky | anon | Probe | Geolocates IP addresses anonymously via Tor |
| `header_bot` | risky | anon | Probe | Fetches and analyzes HTTP response headers |
| `cert_bot` | danger | anon | Security | Inspects SSL/TLS certificates of domains |
| `robots_bot` | risky | anon | Probe | Fetches and parses robots.txt from targets |
| `sitemap_bot` | risky | anon | Probe | Fetches and parses XML sitemaps |
| `api_prober` | risky | anon | Probe | Probes REST API endpoints and documents responses |
| `meta_extractor` | risky | anon | Probe | Extracts metadata (title, description, OG tags) from pages |
| `cache_bot` | danger | anon | Probe | Clears application caches and browser data |
| `disk_bot` | risky | anon | Probe | Analyzes disk usage and finds space hogs |
| `service_bot` | risky | anon | Probe | Lists and manages systemd services |
| `firewall_bot` | danger | anon | Security | Inspects and reports iptables/nftables firewall rules |
| `user_bot` | risky | anon | Probe | Audits user accounts and group memberships |
| `kernel_bot` | risky | anon | Probe | Reports kernel version, modules, and dmesg anomalies |
| `boot_bot` | risky | anon | Probe | Analyzes boot time, services, and startup issues |
| `screenshot_bot` | risky | anon | See | Takes and analyzes screenshots silently |
| `clipboard_bot` | risky | anon | See | Monitors and transforms clipboard content |
| `notify_bot` | risky | anon | See | Sends desktop notifications at scheduled times |
| `git_bot` | risky | anon | Probe | Git repository auditor — status, branches, uncommitted changes |
| `docker_bot` | risky | anon | Probe | Monitors Docker containers and images |
| `scheduler_bot` | risky | anon | Probe | Schedules and manages recurring bot tasks |
| `report_bot` | safe | anon | Probe | Compiles results from multiple bots into a report |
| `memory_bot` | risky | anon | Lillith Mind | Maintains and queries the AI's persistent memory store |
| `error_bot` | risky | anon | Lillith Mind | Analyzes and classifies error patterns for advanced handling |
| `tuner_bot` | risky | anon | Lillith Mind | Tunes bot parameters based on success/error history |
| `sentinel` | danger | anon | Security | Continuous security watchdog — alerts on anomalies |
| `honeypot` | danger | anon | Security | Monitors honeypot files for unauthorized access |
| `backup_bot` | danger | anon | Probe | Creates encrypted backups of important directories |
| `time_bot` | risky | anon | Probe | Time zone conversion and world clock utility |
| `hash_bot` | risky | anon | Probe | Computes cryptographic hashes of files or strings |
| `proxy_bot` | risky | anon | Network | Fetches fresh proxy lists and validates them |
| `idle_50` | risky | anon | Probe | Reserved slot — assign custom task in settings |

## Senses

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `screenshot_analyzer` | safe | main | See | Captures the screen or a region, then uses a vision-capable local LLM (LLaVA, Moondream, etc.) to analyze and describe the content. |
| `screenshot_bot` | risky | anon | See | Takes and analyzes screenshots silently |
| `clipboard_bot` | risky | anon | See | Monitors and transforms clipboard content |
| `notify_bot` | risky | anon | See | Sends desktop notifications at scheduled times |

## Body

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `avatar_window` | safe | infra | Avatar | Patrol, snap-to-window, speech bubbles, security alert reactions |
| `movement_learner` | safe | infra | Poses | ML gesture learning and playback |
| `pose_map` | safe | infra | Poses | Named poses from assets/POSE_MAP.txt |
| `hid_monitor` | safe | infra | Avatar | Global keyboard/mouse proximity reactions (hover pose, debounced) |
| `system_event_watcher` | safe | infra | Avatar | CPU/RAM/network threshold watchers for busy/alert/connection_lost poses |
| `sprite_sheet` | safe | infra | Avatar | Walk-cycle sprite sheets from assets/sheets/ (walk_left, walk_right, walk_page5) |

## Hands

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `desktop_control` | risky | infra | Probe | Focus windows, type text, move mouse, click, clipboard — Hands subsection |

## Network

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `tor_router` | risky | infra | Network | TorRouter, MacRandomizer, AnonNetwork — Tor circuits and exit IP |
| `netcontrol` | danger | infra | Network | KillSwitch, MacRandomizer, NetMonitor — network kill switch and MAC rotation |
| `ghost_scout` | risky | anon | Probe | Anonymous web recon — fetches target pages through Tor |
| `port_scanner` | risky | anon | Probe | Scans ports on a target host (local network only) |
| `dns_probe` | risky | anon | Probe | DNS resolution and reverse lookup via Tor-safe methods |
| `tor_circuit` | risky | anon | Network | Manages Tor circuits and verifies exit node anonymity |
| `net_traffic` | risky | anon | Network | Monitors network connections and bandwidth |
| `whois_bot` | risky | anon | Probe | WHOIS lookups via Tor |
| `ip_geo` | risky | anon | Probe | Geolocates IP addresses anonymously via Tor |
| `header_bot` | risky | anon | Probe | Fetches and analyzes HTTP response headers |
| `robots_bot` | risky | anon | Probe | Fetches and parses robots.txt from targets |
| `sitemap_bot` | risky | anon | Probe | Fetches and parses XML sitemaps |
| `api_prober` | risky | anon | Probe | Probes REST API endpoints and documents responses |
| `proxy_bot` | risky | anon | Network | Fetches fresh proxy lists and validates them |

## Mind

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `memory_bot` | risky | anon | Lillith Mind | Maintains and queries the AI's persistent memory store |
| `error_bot` | risky | anon | Lillith Mind | Analyzes and classifies error patterns for advanced handling |
| `tuner_bot` | risky | anon | Lillith Mind | Tunes bot parameters based on success/error history |

## Forge

| Name | Risk | Source | Tab | Description |
|------|------|--------|-----|-------------|
| `forge_pose` | safe | infra | Forge | Forge new avatar poses via movement_learner |
| `forge_tool` | risky | infra | Forge | LLM-forged custom bot tools in ~/.aether/generated/tools/ |
| `forge_script` | risky | infra | Forge | LLM-forged scripts with forge_log.jsonl audit trail |

## Risk Levels

- **safe** — read-only or low impact
- **risky** — modifies state; confirmation may apply
- **danger** — security/cleanup/backup; always confirm
