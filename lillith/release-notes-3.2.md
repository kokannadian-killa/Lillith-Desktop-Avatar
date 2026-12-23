**Lillith release 3.2: everything in one download.** Built from 029612b (ci/batch17, CI green, 1028 tests, 208 clips).

## Install (Linux)
Download all of the files below into one folder, then run:
```
bash join-and-verify.sh
unzip Lillith-main-linux.zip && cd Lillith-main-linux && ./install.sh
```
The zip is split into 3 parts because uploads cut off at about 1 GB. To join them by hand: `cat Lillith-main-linux.zip.part1 Lillith-main-linux.zip.part2 Lillith-main-linux.zip.part3 > Lillith-main-linux.zip`, then `sha256sum -c Lillith-main-linux.zip.sha256`.

Install first (Garuda): `sudo pacman -S --needed llama-cpp ffmpeg python unzip`. The bundled llama-server is used first; pacman's llama-cpp is only the fallback.

## What's in it
- The `lillith`, `lillith-settings` and `lillith-setup-wizard` binaries, all 208 poses, the art-kit, and the full offline voice kit (models and offline wheels).
- A bundled llama-server (llama.cpp b11829, CPU, plus an optional Vulkan build that's never picked automatically), with its license. It's installed to `~/.local/share/lillith/llama/` and runs on 127.0.0.1 only.
- No model is bundled (`bundle/models/` has only a README). The installer finds `~/AI/models/dolphin3.0-llama3.2-3b-q4_k_m.gguf` and never downloads anything.

## New since 3.1
- **14 new poses (194 → 208):** 4 from slutty-poses-20, plus 10 tease and squeeze clips.
- **Push-to-talk asks with a card on every press.** The hot-mic race and the leftover-token hole are fixed: the safeword, stop, cancel and a timed-out or closed card all revoke the mic token.
- **A typed or spoken "yes" can never approve,** in the chat bubble or the console. Only a mouse click on Yes on the card counts.
- **Gated legacy launches:** the KDE kwinrc edit now needs a card, and the exempt launches are audit-only.
- **Memory wiring.**
- **Cloned-voice re-probe:** if the voice daemon starts after Lillith does, she switches to it. Each spoken line now has a deadline, so a stuck voice can't hang her.
- **Windows voice support.**
- **Android:** text cleanup before speech, and the voice assets.

## Known issues
- If the cloned-voice daemon stops after Lillith has switched to it, she can go quiet instead of falling back to the built-in voice, and the fallback doesn't show a warning yet. Restarting Lillith fixes it. The fix is coming in the next build.
- Linux only. There's no Windows zip yet.
- This zip was checked offline: the joined parts match the sha256, every file's CRC checks out, the binaries load all 208 clips, and the bundled llama-server runs. The full voice install and Vulkan weren't re-tested (same voice kit as 3.1).
