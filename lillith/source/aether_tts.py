"""
Text-to-Speech (offline) — Piper TTS (preferred) or espeak fallback.

Piper:
  Fast, high-quality neural TTS that runs entirely offline.
  https://github.com/rhasspy/piper
  Install on Arch:  yay -S piper-tts-bin
  Or download binary + ONNX voice model from GitHub releases.

Coqui TTS (alternative):
  pip install TTS

espeak-ng (fallback):
  sudo pacman -S espeak-ng
"""

import subprocess
import threading
import tempfile
from pathlib import Path
from typing import Optional

from .. import logger as log
from ..config import get as cfg_get, AETHER_DIR


VOICES_DIR = AETHER_DIR / "voices"    # store downloaded Piper voice models here


class TextToSpeech:
    """
    Offline TTS with automatic engine fallback:
      1. Piper (best quality)
      2. Coqui TTS (good quality, slower)
      3. espeak-ng (always available on Arch)
    """

    def __init__(self, engine: Optional[str] = None) -> None:
        self._engine = engine or cfg_get("voice.tts_engine") or "piper"
        self._voice  = cfg_get("voice.tts_voice") or "en_US-lessac-medium"
        self._lock   = threading.Lock()

    # ── Public API ─────────────────────────────────────────────────────────────

    def speak(self, text: str, blocking: bool = False) -> None:
        """Speak text asynchronously (or synchronously if blocking=True)."""
        if blocking:
            self._speak_internal(text)
        else:
            t = threading.Thread(target=self._speak_internal, args=(text,), daemon=True)
            t.start()

    def speak_async(self, text: str) -> threading.Thread:
        t = threading.Thread(target=self._speak_internal, args=(text,), daemon=True)
        t.start()
        return t

    def is_available(self) -> bool:
        return (
            self._piper_available()
            or self._coqui_available()
            or self._espeak_available()
        )

    # ── Internal dispatcher ────────────────────────────────────────────────────

    def _speak_internal(self, text: str) -> None:
        with self._lock:
            if self._engine == "piper" and self._piper_available():
                self._speak_piper(text)
            elif self._engine == "coqui" and self._coqui_available():
                self._speak_coqui(text)
            else:
                self._speak_espeak(text)

    # ── Piper ──────────────────────────────────────────────────────────────────

    def _piper_available(self) -> bool:
        r = subprocess.run(["which", "piper"], capture_output=True)
        return r.returncode == 0

    def _speak_piper(self, text: str) -> None:
        # Find voice model file
        voice_file = VOICES_DIR / f"{self._voice}.onnx"
        if not voice_file.exists():
            log.warning(
                f"Piper voice model not found: {voice_file}. "
                f"Download from https://huggingface.co/rhasspy/piper-voices"
            )
            self._speak_espeak(text)
            return

        try:
            with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tf:
                wav_path = tf.name

            proc = subprocess.Popen(
                ["piper", "--model", str(voice_file), "--output_file", wav_path],
                stdin=subprocess.PIPE,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            proc.communicate(input=text.encode(), timeout=60)

            # Play with aplay or paplay
            for player in ["paplay", "aplay", "play"]:
                r = subprocess.run(
                    ["which", player], capture_output=True
                )
                if r.returncode == 0:
                    subprocess.run([player, wav_path], timeout=120)
                    break

            Path(wav_path).unlink(missing_ok=True)
        except Exception as exc:
            log.error(f"Piper TTS error: {exc}")
            self._speak_espeak(text)

    # ── Coqui TTS ─────────────────────────────────────────────────────────────

    def _coqui_available(self) -> bool:
        try:
            import TTS
            return True
        except ImportError:
            return False

    def _speak_coqui(self, text: str) -> None:
        try:
            from TTS.api import TTS as CoquiTTS
            import sounddevice as sd
            import numpy as np

            tts = CoquiTTS("tts_models/en/ljspeech/tacotron2-DDC")
            with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tf:
                wav_path = tf.name
            tts.tts_to_file(text=text, file_path=wav_path)
            subprocess.run(["aplay", wav_path], timeout=120)
            Path(wav_path).unlink(missing_ok=True)
        except Exception as exc:
            log.error(f"Coqui TTS error: {exc}")
            self._speak_espeak(text)

    # ── espeak-ng fallback ─────────────────────────────────────────────────────

    def _espeak_available(self) -> bool:
        r = subprocess.run(["which", "espeak-ng"], capture_output=True)
        return r.returncode == 0

    def _speak_espeak(self, text: str) -> None:
        try:
            subprocess.run(
                ["espeak-ng", "-s", "150", "-p", "40", text],
                timeout=60,
                capture_output=True,
            )
        except FileNotFoundError:
            log.warning("No TTS engine found. Install: sudo pacman -S espeak-ng")
        except Exception as exc:
            log.error(f"espeak error: {exc}")
