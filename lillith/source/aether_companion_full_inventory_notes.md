Here is the full inventory of what Lillith/Aether actually has, pulled from every folder under LillithDesktopCompanion/aether-companion/ (mirrored almost 1:1 in DesKToPD/).

Total callable tools for the LLM: 55 — 5 main bots + 50 anon bots, all wired through UnifiedToolRegistry.

Architecture at a glance
GUI (gui/)
Brain (brain/)
55 Tools
Infrastructure
Main Window + Tabs
Avatar Window
Orb / Toolbar / Forge
Agent Loop
Thought Stream
Brain Terminal Panel
5 Main Bots
50 Anon Bots
Trace Wiper
Tor + MAC
Net Control
CAI Security
Desktop Control
aether/bots/ — 5 main LLM tools
Bot	Actions	What it does
file_organizer
scan, organize, cleanup, report
Sort files by extension into folders, reports, empty-dir cleanup
screenshot_analyzer 📸
capture, analyze, region
Screen capture (scrot/import/gnome-screenshot) + vision LLM (llava, moondream, bakllava, minicpm-v)
system_monitor
snapshot, disk_usage, services, kill_proc
CPU/RAM/disk/network/process stats; kill processes (confirmed)
productivity
add_task, list_tasks, done_task, pomodoro, clipboard_read/write, open_app
Tasks, Pomodoro timers, clipboard, app launcher
web_scraper
fetch, extract, summarize, search_ddg
HTTP fetch (confirmed), HTML extraction, LLM summarize, DuckDuckGo search
Also here:

base_bot.py — confirmation gates, activity logging, risk levels
tool_registry.py — unifies all 55 tools, risk tagging, kill-switch per bot, confirmation flow
aether/anon_bots/ — 50-bot network ark + trace infrastructure
Trace Wiper (trace_wiper.py) — runs on every anon bot job
Not a separate bot — it's the zero-trace engine wrapped around all 50 workers:

Function	Purpose
BotWorkspace
Context manager: RAM tmpdir → work → wipe on exit
make_anon_tmpdir()
Creates workspace in /dev/shm (RAM disk), falls back to /tmp
wipe_directory()
Recursive overwrite (3 passes random bytes) + delete
_overwrite_file()
Secure file wipe before unlink
shred_file()
Uses system shred -uz when available
wipe_python_cache()
Clears __pycache__ / .pyc
Every anon bot run in anon_worker.py does: Tor ensure → RAM workspace → execute → auto-wipe → feed memory.

Tor Router (tor_router.py)
Component	Capabilities
TorRouter
Check/start Tor, SOCKS5 proxies, NEWNYM circuit renewal, exit IP check
MacRandomizer
Per-interface MAC rotation via macchanger
AnonNetwork
Singleton: Tor + MAC rotate every 5 circuit renewals
Anon Worker base (anon_worker.py)
Thread-safe job runner with per-bot kill switch
Status: IDLE, WORKING, DONE, ERROR, OFFLINE
Job metrics, error tracking, thought-stream logging
Bot Pool (bot_pool.py)
Manages all 50 bots as singleton pool
Per-bot enable/disable, dispatch tasks, kill-all / revive-all
Hooks into Bot Pool GUI panel
Memory Feeder (memory_feeder.py)
Writes every job result to ~/.aether/bot_memory.jsonl
Tracks error patterns in ~/.aether/error_patterns.json
Powers MemoryBot, ErrorBot, TunerBot learning loop
All 50 anon bots (bot_registry.py)
#	Name	Specialty	Description
1
ghost_scout
recon
Anonymous web recon through Tor
2
shadow_search
search
DuckDuckGo search via Tor
3
phantom_scraper
scraping
Extract clean text from pages anonymously
4
null_trace
cleanup
Wipes temp files, caches, browser artifacts
5
vault_keeper
file_ops
Secure file ops — encrypt, move, organize
6
data_miner
data
Extract JSON/CSV from web endpoints
7
cipher_agent
crypto
Fernet encrypt/decrypt files
8
log_hunter
logs
Search journalctl for patterns
9
process_watcher
processes
Top processes by CPU/RAM
10
port_scanner
recon
Port scan common ports on host
11
dns_probe
recon
DNS resolution / reverse lookup
12
tor_circuit
anonymity
Renew Tor circuit + verify exit IP
13
sys_auditor
security
Audit ss/who/last for security issues
14
file_indexer
file_ops
Index dirs, find largest files
15
dupe_hunter
file_ops
Find duplicate files by MD5 hash
16
mem_sweeper
cleanup
RAM cache report + sync
17
cron_watcher
system
List crontab + systemd timers
18
pkg_auditor
system
Check pacman for pending updates
19
env_scanner
security
Scan env vars for exposed secrets/keys
20
ssh_key_bot
security
Audit ~/.ssh keys and known_hosts
21
net_traffic
network
Active connections + bandwidth stats
22
torrent_bot
download
Torrent search (configurable client)
23
pastebin_bot
data
Fetch public pastes for intel
24
whois_bot
recon
WHOIS lookups
25
ip_geo
recon
IP geolocation via Tor
26
header_bot
recon
HTTP response header analysis
27
cert_bot
security
SSL/TLS certificate inspection
28
robots_bot
recon
Fetch/parse robots.txt
29
sitemap_bot
recon
Fetch/parse XML sitemaps
30
api_prober
recon
Probe REST API endpoints (/api, /swagger, etc.)
31
meta_extractor
data
Extract title, description, OG tags
32
cache_bot
cleanup
Clear Chrome/Firefox/pip/thumbnail caches
33
disk_bot
system
df -h + home directory size analysis
34
service_bot
system
List running systemd services
35
firewall_bot
security
Inspect iptables/nftables rules
36
user_bot
system
Audit logged-in users, groups
37
kernel_bot
system
Kernel version + dmesg warnings
38
boot_bot
system
systemd-analyze boot blame
39
screenshot_bot
desktop
Silent screenshot to anon workspace (scrot)
40
clipboard_bot
desktop
Read/transform clipboard
41
notify_bot
desktop
Send desktop notifications
42
git_bot
dev
Git status + recent commits
43
docker_bot
dev
Docker container/image monitor
44
scheduler_bot
tasks
Schedule recurring bot tasks
45
report_bot
reporting
Compile multi-bot reports
46
memory_bot
ml
Query persistent bot memory store
47
error_bot
ml
Classify error patterns from history
48
tuner_bot
ml
Auto-tune retry delays/timeouts from history
49
sentinel
security
Watchdog — flag suspicious outbound ports
50
honeypot
security
Monitor honeypot file at ~/.aether/.honeypot
51
backup_bot
backup
Encrypted tar backups
52
time_bot
utility
UTC/local time
53
hash_bot
crypto
MD5/SHA256/SHA512 hashing
54
proxy_bot
anonymity
Fetch/validate proxy lists via Tor
55
idle_50
reserved
Custom task slot
(Registry asserts exactly 50 — the table above lists all registered classes.)

Screenshot note: You have two screenshot paths:

Main screenshot_analyzer — full vision LLM analysis, saves to ~/.aether/screenshots/
Anon screenshot_bot — silent capture into RAM workspace (wiped after job)
aether/netcontrol/ — hardware & network control
Module	Capabilities
KillSwitch
rfkill WiFi block/unblock, nmcli networking off/on, master toggle kills all interfaces
MacRandomizer
Rotate MAC per interface, auto-rotation timer (default 5 min), list all MACs
NetMonitor
Live interface state/MAC/Tor status/nmcli snapshot, polling with callbacks
GUI: gui/network_panel.py exposes kill switch, MAC randomizer (manual + auto), Tor start/new circuit/exit IP, interface table.

aether/cai/ — automated security tool
Module	Capabilities
CaiController
Auto-find cai binary (config → PATH → common paths), start/stop subprocess, send commands
Commands
scan, monitor, status
Alerts
Keyword detection (alert, intrusion, attack, anomaly, threat…) → thought stream + avatar hook
CaiPanel
Embedded terminal UI: START/SCAN/STATUS, live output, command entry
Config key: cai.binary in ~/.aether/config.json

aether/system/ — desktop & OS integration
desktop_control.py — full desktop control API
Function	Capability
get_active_window()
Focused window title + PID
list_windows() / list_windows_geometry()
All open windows with x/y/w/h
window_at_point(x, y)
Window under cursor
get_taskbar_y()
Taskbar patrol Y coordinate
focus_window(name)
Raise window by partial name
get_selected_text()
Currently selected on-screen text
get_clipboard() / set_clipboard()
xclip / xsel / wl-copy
type_text(text)
xdotool keyboard simulation
key_press(combo)
Key combos (ctrl+c, super+d, etc.)
move_mouse(x, y)
Mouse pointer control
click(button)
Left/middle/right click
open_file(path)
xdg-open
get_screen_resolution()
Screen dimensions
Used by avatar (patrol, window snap, anchoring). Not yet a standalone LLM bot, but the primitives are all there.

Other system modules
Module	Purpose
hotkeys.py
Global hotkeys via pynput (Ctrl+Alt+A, O, V)
tray_icon.py
System tray show/hide/quit
notifications.py
Desktop notifications via notify-send
aether/avatar/ — animated desktop companion + HID
Module	Capabilities
avatar_window.py
Transparent always-on-top window, taskbar patrol, drop-to-sit on title bars, speech bubbles, security alert reactions
avatar_state.py
State machine: idle, patrol, sit, thinking, waiting, drag, etc.
hid_monitor.py
Global keyboard burst + mouse proximity detection (pynput)
system_event_watcher.py
CPU/RAM/network event polling
event_watcher.py
Window open/close/focus change detection
gesture_map.py
Maps events → poses/animations (LLM thinking, CPU high, errors, HID near…)
animator.py
Float, bounce, wave, stab, think, dance, salute, nod, shrug, facepalm…
pose_map.py
POSE_MAP.txt pose loading/swapping
sprite_sheet.py
Walk cycle sheets, sidecar metadata, frame slicing
movement_learner.py
Gesture scoring, variation generation, adaptive movement library
body_segmenter.py
Background removal, body region segmentation
image_loader.py
Avatar load (static/GIF), default avatar generation, shadows
avatar_settings.py
Settings panel: image, patrol, HID reactions, pose map
onboarding.py
First-run avatar onboarding dialog
Assets: assets/POSE_MAP.txt, sprite sheets, default Lillith avatar, walk cycle JSON.

aether/brain/ — agent & live thinking
Module	Capabilities
agent.py
Chat loop, tool calling, JSON fallback for non-tool models, confirmation handling, up to 8 tool iterations
thought_stream.py
Global event bus: REASON, ACTION, RESULT, WARN, ERROR, BOT, NET, SEC, SYSTEM
brain_terminal.py
Live terminal display of thought stream
brain_panel.py (gui)
Brain tab UI
aether/llm/ — model setup & tailoring
Module	Capabilities
gguf_inspector.py
Inspect local GGUF model files
model_profiles.py
Model family profiles, context size recommendations
modelfile_tailor.py
Build Ollama Modelfiles from user personality drafts
model_wizard.py (gui)
First-run: scan models, pick GGUF, write personality, preview Modelfile, upload avatar
personality_editor.py (gui)
Edit Lillith's system prompt / personality
aether/voice/ — offline speech
Module	Capabilities
stt.py
Offline Whisper STT (sounddevice), push-to-talk
tts.py
Piper → Coqui → espeak-ng fallback chain
aether/gui/ — full UI surface
Module	Tab / Role
main_window.py
Chat, bot quick-launch bar, bottom tabs, agent wiring, trace streaming
bot_panel.py
⚔ Bots — 50-bot pool cards, kill/revive all, dispatch, metrics
network_panel.py
🗡 Network — kill switch, MAC, Tor
cai_launcher.py
⚔ Security — CAI terminal
brain_panel.py
🔪 Brain — live thought terminal
activity_log.py
🔪 Log — timestamped session log
avatar_settings tab
🔪 Avatar — companion settings
confirmation_dialog.py
Safety gate before risky/danger actions
thinking_box.py
Floating chain-of-thought overlay
orb_widget.py
Draggable status orb (color = state)
toolbar_icon.py
Floating toolbar quick-access
forge_screen.py
Animated startup splash
blood_drip.py
Visual effect
theme.py
Garuda cyber-dragon palette + trace message colors
model_wizard.py
First-run wizard
Main window tabs: Brain | Bots | Network | Security | Log | Avatar | Settings | About

aether/logging/ + root infrastructure
Module	Purpose
session_logger.py
Per-session JSONL + plain-text transcripts in logs/sessions/
logger.py
Activity log → ~/.aether/logs/
config.py
All settings in ~/.aether/config.json
ollama_client.py
Ollama health, model list, streaming chat/generate, multimodal
main.py
Entry: forge → wizard → main window → avatar → orb → tray → hotkeys
CLI flags: --no-tray, --no-hotkeys, --no-orb, --no-avatar, --no-forge, --no-toolbar, --reset-wizard

installers/ + setup.sh
Cross-platform installers: Arch (setup.sh), Debian, Fedora, macOS, Windows PowerShell, plus install.py.

Risk levels (how the agent treats tools)
From tool_registry.py:

Risk	Tools
safe
screenshot_analyzer, some audit/report bots
risky
file_organizer, productivity, web_scraper, most recon/scraping/desktop bots
danger
cleanup bots (null_trace, cache_bot, mem_sweeper), security bots (sentinel, honeypot), backup_bot
All risky/danger actions go through the confirmation dialog before execution.

What the README doesn't mention (but exists)
50 anon bots + Bot Pool panel
Trace wiper (RAM workspaces, secure overwrite)
Tor + MAC randomization stack
Network kill switch
CAI security integration
Full desktop control API
HID/hardware proximity reactions
Avatar animation system + movement learner
Brain thought stream + live terminal
Session JSONL logging
Model wizard / Modelfile tailor
Anon screenshot_bot (separate from main vision analyzer)
Quick reference: screenshot + trace cleanup stack
User asks Lillith to "see my screen"
  → screenshot_analyzer (main bot)
     → scrot/import capture → ~/.aether/screenshots/
     → base64 → Ollama vision model (llava/moondream)
Anon bot runs any job
  → BotWorkspace opens /dev/shm/aether_XXXX/
     → bot works in RAM
     → trace_wiper overwrites + deletes everything
     → memory_feeder logs distilled result to bot_memory.jsonl
User dispatches null_trace or cache_bot
  → wipes ~/.cache, /tmp, browser caches (bot-level cleanup)
Network identity rotation
  → tor_circuit renews exit node
  → every 5 circuits: MacRandomizer rotates all interface MACs
That is everything currently in the codebase across all folders. If you want this turned into an updated README or a single CAPABILITIES.md manifest so nothing gets missed again, switch to Agent mode and I can write it.
