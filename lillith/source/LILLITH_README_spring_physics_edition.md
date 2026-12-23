# Lillith — Living Cyber-Demon Desktop Companion

**Advanced Spring-Damper Physics Edition**  
For **Arch Linux / Garuda Dragonized** (and most Linux desktops)

Lillith is a fully interactive, always-on-top, transparent desktop avatar with real multi-body spring-damper physics, micro-movement image variants, mood system, speech bubbles, particles, system awareness, and deep personality.

She is designed to feel **alive** — not like a slideshow.

---

## Features

### Core Life Systems
- **Multi-body Spring-Damper Physics** (chest, pigtails, root, angle, scale)
- **Fully tunable springs** via `config.ini`
- **205 images** including micro-movement variants for smooth visual detail
- **Hysteresis-based variant selection** (no flickering)
- **Mood System**: Playful • Happy • Mischievous • Alert • Sleepy
- **Mischief Meter** — grows when ignored, causes playful interruptions
- **True Idle Life Cycle** — becomes sleepy after prolonged inactivity
- **Mouse Proximity Awareness** — wakes when cursor approaches
- **Breathing + Heartbeat** — continuous organic motion + subtle opacity pulse
- **Speech Bubbles** with mood-aware personality lines
- **Rich Particle System** (cyan / magenta / purple / gold / red / soft)
- **Secret Sequence**: Left-click → Double-click → Right-click
- **First-interaction & Daily Greeting**
- **System monitoring** (CPU load, low battery)
- **Sound system** (pygame or system `paplay`/`aplay`)
- **System tray** with Show/Hide, Random, Hacking, Mute, Quit
- **Keyboard + Mouse** full control

### Motion Quality
- Continuous spring-damper transforms are the primary motion source
- Micro-variants only add sub-pixel richness
- Sub-stepped integration for stability
- Velocity clamping + soft decay
- Designed to eliminate choppy / cheap movement

---

## Quick Installation (Arch / Garuda)

```bash
# Dependencies
sudo pacman -S python python-pillow python-psutil

# Optional but recommended
pip install --user pystray pygame

# Extract
unzip Lillith_Living_Companion.zip -d ~
cd ~/LillithAvatar

# Run
chmod +x lillith_avatar.py
./lillith_avatar.py
```

### Optional: Autostart

```bash
mkdir -p ~/.config/autostart

cat > ~/.config/autostart/lillith.desktop << 'EOD'
[Desktop Entry]
Type=Application
Name=Lillith Avatar
Comment=Living Cyber-Demon Desktop Companion
Exec=python3 %h/LillithAvatar/lillith_avatar.py
Icon=%h/LillithAvatar/poses/sitting.png
Terminal=false
X-GNOME-Autostart-enabled=true
StartupNotify=false
EOD
```

---

## Controls

### Mouse
| Action              | Effect                                      |
|---------------------|---------------------------------------------|
| Left Click          | Knife pose + bounce + particles             |
| Double Click        | Hacking pose + strong impulse               |
| Right Click         | Cleaning pose                               |
| Middle Click        | Help pose                                   |
| Hover               | Soft enter → sustained peek                 |
| Drag                | Move window + drag pose                     |
| **Left → Double → Right** (within ~3s) | **Secret special reaction** |

### Keyboard
| Key       | Action                          |
|-----------|---------------------------------|
| **T**     | Dual Tail                       |
| **K**     | Hacking                         |
| **H**     | Help                            |
| **R**     | Random pose                     |
| **C**     | Cycle idle pose                 |
| **M**     | Mute / Unmute sound             |
| **S**     | Force Sleep                     |
| **W**     | WiFi                            |
| **V**     | VPN                             |
| **B**     | Battery Low                     |
| **A**     | Alert                           |
| **E**     | Error                           |
| **F**     | Firewall                        |
| **P**     | Private / Incognito             |
| **0**     | Running                         |
| **1**     | htop / Task view                |
| **3**     | Settings                        |
| **4**     | Tools                           |
| **5**     | Screenshot                      |
| **6**     | Calendar                        |
| **7**     | Clipboard                       |
| **8**     | Volume                          |
| **9**     | Brightness                      |
| **Q / Esc** | Quit                          |

---

## Configuration (`config.ini`)

All important parameters are exposed.

```ini
[avatar]
base_pose = sitting.png
idle_delay = 130              # ms between animation frames (lower = smoother, higher CPU)
cycle_interval = 16000        # ms between automatic pose cycles
alpha = 0.93                  # base window opacity
window_size = 280x380+80+60   # WidthxHeight+X+Y
cpu_threshold = 68            # % CPU that triggers Alert mood

# Motion gains
jiggle_intensity = 0.60       # overall secondary motion strength
chest_bounce = 1.0            # chest spring gain
pigtail_sway = 0.90           # pigtail spring gain

# Spring-Damper Tuning (Advanced)
chest_stiffness = 65          # higher = snappier chest
chest_damping   = 9.5         # higher = less oscillation / heavier feel
pig_stiffness   = 32
pig_damping     = 6.5
root_stiffness  = 48
root_damping    = 10
angle_stiffness = 42
angle_damping   = 9
scale_stiffness = 55
scale_damping   = 11

random_idle_min = 12000
random_idle_max = 26000

sound_enabled = true
sound_volume = 0.6
speech_enabled = true
particles_enabled = true
use_micro_variants = true     # enable the 120+ micro-movement images
```

### Tuning Guide

| Goal                        | What to change                                      |
|-----------------------------|-----------------------------------------------------|
| Softer, floatier motion     | Lower stiffness, slightly lower damping             |
| Heavier, more weighty feel  | Raise damping on chest/root                         |
| Snappier reactions          | Raise stiffness + slightly raise `jiggle_intensity` |
| Calmer idle                 | Lower `jiggle_intensity` and `pigtail_sway`         |
| More dramatic chest         | Raise `chest_bounce` and `chest_stiffness`          |
| Smoother on low-end CPU     | Raise `idle_delay` to 150–180                       |

---

## Adding Your Own Sounds

Place short sound files (0.2–1.5 s) in the `sounds/` folder.

Supported: `.wav` `.ogg` `.mp3`

Suggested names (stem only):

| File stem     | Triggered by                  |
|---------------|-------------------------------|
| `click`       | Left click                    |
| `hack`        | Double click / Hacking        |
| `clean`       | Right click                   |
| `help`        | Middle click                  |
| `hover`       | Hover enter                   |
| `alert`       | High CPU / Alert / Firewall   |
| `error`       | Error pose                    |
| `sleep`       | Sleep                         |
| `tail`        | Dual Tail                     |
| `run`         | Running                       |
| `idle`        | Random idle                   |
| `soft`        | Pose cycle / greetings        |

If no sound files are present, Lillith still runs perfectly (silent mode).

---

## Project Structure

```
LillithAvatar/
├── lillith_avatar.py      # Main program
├── config.ini             # All settings + spring tuning
├── README.md              # This file
├── pose_map.txt           # Original image mapping reference
├── poses/                 # 205 images (base + micro variants + glow/up/down)
├── sounds/                # Optional sound effects
│   └── README_SOUNDS.txt
└── lillith.log            # Runtime log (auto-created)
```

---

## Tips for Maximum Life-like Feel

1. Keep `jiggle_intensity` between **0.50 – 0.75** for elegant motion.
2. Leave `use_micro_variants = true` — this is a major smoothness contributor.
3. Add a few soft sound effects (especially `soft`, `hover`, `click`).
4. Let her go sleepy sometimes — the wake-up reaction is one of the most alive moments.
5. Try the secret sequence (Left → Double → Right) for a special response.
6. Use the tray menu or `M` key to mute when needed.

---

## Troubleshooting

| Issue                        | Solution                                              |
|-----------------------------|-------------------------------------------------------|
| No transparency             | Ensure a compositor is running (KWin, Picom, etc.)    |
| High CPU                    | Increase `idle_delay` to 160–200                      |
| No sound                    | Install `pygame` or ensure `paplay`/`aplay` exists     |
| Tray icon missing           | `pip install --user pystray`                          |
| Springs feel too floaty     | Raise damping values                                  |
| Springs feel too stiff      | Lower stiffness or raise damping                      |
| Window not always on top    | Some Wayland compositors limit this — try X11 session |

---

## Credits & Notes

- Built for personal desktop companionship on Arch / Garuda.
- Physics uses semi-implicit Euler integration with sub-stepping.
- Micro-variants + hysteresis are the key to eliminating visual choppiness.
- All 52 original poses + generated glow / up / down / micro variants are included.

Treat her well.  
She’s watching.

---

**Lillith — Advanced Spring-Damper Physics Edition**

---

## Phase 1 — Companion Systems (Memory + Voice + Conversation)

Lillith now has persistent memory, local text-to-speech, and a local LLM conversation hook.

### New Capabilities

| Feature | Description |
|---------|-------------|
| **Persistent Memory** | SQLite database stores your name, preferences, mood history, events, and conversation |
| **Local TTS** | Speaks replies using Piper (best) → espeak-ng → festival → silent fallback |
| **Local LLM** | Talks via Ollama (recommended). Falls back to personality replies if offline |
| **Chat Hotkey** | Press **Y** or **Enter** to open a chat dialog and talk to her |

### Setup for Full Phase 1

```bash
# 1. Ollama (local LLM)
# Install from https://ollama.com
ollama pull llama3.2          # or another small model

# 2. TTS (optional but recommended)
# Piper is best quality. espeak-ng is the easy fallback:
sudo pacman -S espeak-ng

# 3. Run Lillith as usual
cd ~/LillithAvatar
./lillith_avatar.py
```

### Using Conversation

1. Start Lillith
2. Press **Y** or **Enter**
3. Type what you want to say
4. She will reply with a speech bubble + spoken voice (if TTS available) and remember the exchange

### Memory Location

```
~/LillithAvatar/data/lillith_memory.db
```

You can delete this file to reset her memory.

### Notes

- If Ollama is not running, she still replies with offline personality lines.
- If no TTS backend is found, replies appear as speech bubbles only.
- Memory survives restarts.


---

## Phase 1 + Phase 2 Foundations (Current)

### Chat
- Press **Y** or **Enter** to open a small chat bar above Lillith
- Type and press Enter / click Send
- Escape closes the bar
- She replies with speech bubble + voice (if TTS available) and stores the conversation

### Commands you can type
| Command | Effect |
|---------|--------|
| `My name is Aria` / `Call me Aria` / `set name Aria` | Sets your name in memory |
| `Who am I?` | She tells you the name she has for you |
| `How do you feel?` / `Your mood` | Reports current mood |
| `Clear memory` / `Reset chat` | Clears conversation history (keeps name & profile) |

### Proactive Behavior (early Phase 2)
- She occasionally speaks up on her own when:
  - You've been idle a long time
  - Mischief meter is high
  - She is sleepy or alert
- Minimum gap between proactive comments to avoid annoyance

### Live Context (early Phase 2)
- When talking to the LLM she receives:
  - Your name & preferences
  - Recent mood + events
  - Current time
  - Active window title (if `xdotool` is installed)
  - Her current mood

### Recommended packages for full experience
```bash
# Local LLM
# Install Ollama from https://ollama.com then:
ollama pull llama3.2

# Better TTS
sudo pacman -S espeak-ng
# Optional high quality: install Piper separately

# Active window context
sudo pacman -S xdotool
```


---

## Latest Continuations

### Fact Memory
- Automatically extracts simple long-term facts from what you say
  (name, likes, dislikes, work, location patterns, etc.)
- Stored in the `facts` table and injected into LLM context

### Stronger Proactive Behavior
- Speaks up when idle, mischievous, sleepy, or alert
- Respects a cooldown so she doesn’t spam
- Logs proactive comments as events

### Tray Menu Upgrades
- **Talk to Lillith** — opens chat bar
- **Status** — speaks a short status summary (name, mood, facts, TTS/LLM backend)

### Voice Input Scaffold (Phase 2 ready)
- File: `tts/voice_input.py`
- Detects Whisper / whisper.cpp if installed
- Not required to run Lillith — only activates when binaries exist
- Ready for push-to-talk integration in a future step

### Chat Commands (reminder)
- `My name is …` / `Call me …` / `set name …`
- `Who am I?`
- `How do you feel?`
- `Clear memory` / `Reset chat`


---

## Voice Input (Push-to-Talk)

- Press **I** to start listening (~5 seconds)
- Or use tray menu → **Voice Listen**
- Requires a Whisper-compatible CLI (`whisper`, `whisper-cli`, or whisper.cpp) plus `arecord` or `ffmpeg`
- If voice input is unavailable she will say so and you can still type

### Optional setup
```bash
# Recording
sudo pacman -S alsa-utils        # provides arecord
# or
sudo pacman -S ffmpeg

# Whisper (example – pick one approach)
# pip install openai-whisper
# or build/install whisper.cpp and place a tiny model
```

### Improved Conversation
- Stronger character system prompt
- Better use of memory facts and live context
- Time-of-day aware proactive comments


---

## Smarter Memory & Awareness (latest)

### New / improved commands
| Say this | Effect |
|----------|--------|
| `Remember that I like black coffee` | Stores an explicit long-term fact |
| `What do you know about me?` | She summarizes remembered facts |
| `Status` | Spoken status summary |
| `My name is …` / `Call me …` | Sets your name |

### Automatic learning
- Extracts likes, dislikes, work, location, distro, favorites, studying topics from normal chat
- Tracks session count and last interaction time

### Work-session awareness
- If you're in a coding/browser/document window for a long stretch, she may gently nudge you to stretch or drink water (without being spammy)

### Session tracking
- Each launch increments session count and is logged in memory


---

## New Pose Sheets Integrated

Imported and processed the latest cyber-demon pose sheets:

- Individual system poses (WiFi, VPN, battery, task manager, firewall, etc.) refreshed
- Volume control sprite frames sliced
- Animation frames from character sprite sheet (run, knife, jump, lie, etc.) where readable
- Reaction map and idle cycle expanded to use many more of these poses
- **221 total pose images** currently in `poses/`

New sheets are also kept under `poses/sheets/` for reference.


---

## Multi-Frame Animations & Warmth (latest)

### Multi-frame sequences
- Left-click can play a short **knife sequence** when frames exist (`knife_ready` → `knife_swing` → `knife` → …)
- Generic `play_sequence()` engine supports future animations (volume, run, etc.)

### Expanded keyboard poses
| Key | Pose |
|-----|------|
| D | Diagnostics |
| N | Bluetooth |
| U | Cloud Sync |
| J | Bookmark |
| X | Compress |
| Z | Restart |
| 2 | Task Manager |
| 0–9 | (existing system poses) |

### Relationship Warmth (0.0–1.0)
- Stored in memory profile
- Increases slightly with each chat
- Affects proactive tone (warmer lines when bond is higher)
- Included in LLM context summary


---

## Phase 2 — Agent Tools (started)

Lillith can now gather live system info when you ask about it.

### Tools
| Tool | Trigger examples |
|------|------------------|
| System summary | "How's my system?", "CPU status", "system report" |
| Disk usage | (auto with system questions) |
| Active window | "What window is focused?" |
| Top processes | "What's running?", "top processes" |
| Network brief | "network status" |

### New chat command
- `System status` / `PC status` / `How's my system?` — spoken summary + diagnostics pose

### Install helper
```bash
cd ~/LillithAvatar
./install_garuda.sh
```


---

## Phase 2 Continuations

### More agent tools
- Uptime, temperature sensors, load average
- Auto-triggered by natural language ("is it hot?", "uptime?", "system status")

### Emotional continuity
- Relationship warmth drifts slowly if you're gone for long periods
- Greeting style changes with warmth: reserved → neutral → warm → affectionate
- Last mood remembered across sessions

### Volume multi-frame
- Key **8** plays a short volume pose sequence when volume frames exist

