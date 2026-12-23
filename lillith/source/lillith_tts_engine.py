"""
Lillith Local TTS Engine
Priority: Piper → espeak-ng → festival → print fallback
"""

from __future__ import annotations
import subprocess
import threading
import shutil
import tempfile
import os
from pathlib import Path
from typing import Optional

APP_DIR = Path(__file__).resolve().parent.parent


class TTSEngine:
    def __init__(self, enabled: bool = True, voice: str = "default"):
        self.enabled = enabled
        self.voice = voice
        self.backend = self._detect_backend()
        print(f"TTS backend: {self.backend or 'none (silent)'}")

    def _detect_backend(self) -> Optional[str]:
        # Piper (best quality local)
        if shutil.which("piper"):
            return "piper"
        # Check common piper locations
        for p in ("/usr/bin/piper", Path.home() / ".local/bin/piper"):
            if Path(p).exists():
                return "piper"
        if shutil.which("espeak-ng") or shutil.which("espeak"):
            return "espeak"
        if shutil.which("festival"):
            return "festival"
        if shutil.which("spd-say"):
            return "spd-say"
        return None

    def speak(self, text: str, block: bool = False):
        if not self.enabled or not text or not text.strip():
            return
        text = text.strip()
        if len(text) > 400:
            text = text[:400] + "..."

        def _run():
            try:
                if self.backend == "piper":
                    self._piper(text)
                elif self.backend == "espeak":
                    self._espeak(text)
                elif self.backend == "festival":
                    self._festival(text)
                elif self.backend == "spd-say":
                    self._spd_say(text)
                else:
                    print(f"[Lillith]: {text}")
            except Exception as e:
                print(f"TTS error: {e}")

        if block:
            _run()
        else:
            threading.Thread(target=_run, daemon=True).start()

    def _piper(self, text: str):
        """Piper TTS – high quality neural voices."""
        # Try to find a voice model
        voice_paths = [
            Path.home() / ".local/share/piper/voices",
            Path("/usr/share/piper/voices"),
            APP_DIR / "tts" / "voices",
        ]
        model = None
        for vp in voice_paths:
            if vp.exists():
                # Prefer English female voices
                for pattern in ("*en*female*.onnx", "*en_US*.onnx", "*en*.onnx", "*.onnx"):
                    found = list(vp.rglob(pattern))
                    if found:
                        model = found[0]
                        break
            if model:
                break

        if model is None:
            # Fallback to espeak if no piper model
            self._espeak(text)
            return

        with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as f:
            wav = f.name
        try:
            cmd = ["piper", "--model", str(model), "--output_file", wav]
            proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            proc.communicate(input=text.encode("utf-8"), timeout=30)
            # Play
            for player in (["paplay", wav], ["pw-play", wav], ["aplay", "-q", wav], ["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet", wav]):
                try:
                    subprocess.run(player, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
                    break
                except (FileNotFoundError, subprocess.CalledProcessError):
                    continue
        finally:
            try:
                os.unlink(wav)
            except Exception:
                pass

    def _espeak(self, text: str):
        bin_name = "espeak-ng" if shutil.which("espeak-ng") else "espeak"
        # Slightly higher pitch, feminine
        cmd = [bin_name, "-v", "en+f3", "-s", "145", "-p", "50", text]
        subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def _festival(self, text: str):
        subprocess.Popen(
            ["festival", "--tts"],
            stdin=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL
        ).communicate(input=text.encode("utf-8"))

    def _spd_say(self, text: str):
        subprocess.Popen(["spd-say", "-r", "5", "-p", "20", text],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
