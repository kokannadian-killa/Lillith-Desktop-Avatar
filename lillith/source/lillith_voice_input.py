"""
Lillith Voice Input Scaffold (Phase 2)
Optional: Whisper.cpp / whisper CLI for speech-to-text.

This is a ready hook. It does not require Whisper to be installed
to run Lillith — it only activates when the binary is present.
"""

from __future__ import annotations
import subprocess
import shutil
import tempfile
import os
import threading
from typing import Optional, Callable
from pathlib import Path


class VoiceInput:
    def __init__(self):
        self.backend = self._detect()
        print(f"Voice input backend: {self.backend or 'none'}")

    def _detect(self) -> Optional[str]:
        if shutil.which("whisper"):
            return "whisper"
        if shutil.which("whisper.cpp") or shutil.which("main"):  # common whisper.cpp binary names
            return "whisper.cpp"
        # Check for whisper-cli style
        if shutil.which("whisper-cli"):
            return "whisper-cli"
        return None

    def available(self) -> bool:
        return self.backend is not None

    def listen_once(self, duration_sec: float = 5.0, on_result: Optional[Callable[[str], None]] = None):
        """
        Record a short clip from default mic and transcribe.
        Requires: arecord/ffmpeg + whisper-compatible CLI.
        """
        if not self.backend:
            if on_result:
                on_result("")
            return

        def _worker():
            wav = None
            try:
                with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as f:
                    wav = f.name
                # Record
                rec_cmd = None
                if shutil.which("arecord"):
                    rec_cmd = ["arecord", "-d", str(int(duration_sec)), "-f", "cd", "-t", "wav", wav]
                elif shutil.which("ffmpeg"):
                    rec_cmd = ["ffmpeg", "-y", "-f", "pulse", "-i", "default", "-t", str(duration_sec), wav]
                if not rec_cmd:
                    if on_result:
                        on_result("")
                    return
                subprocess.run(rec_cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=duration_sec+5)

                # Transcribe
                text = ""
                if self.backend == "whisper":
                    out = subprocess.check_output(
                        ["whisper", wav, "--model", "tiny", "--language", "en", "--output_format", "txt"],
                        stderr=subprocess.DEVNULL, timeout=60
                    )
                    # whisper writes a .txt file next to wav
                    txt_path = wav.replace(".wav", ".txt")
                    if os.path.exists(txt_path):
                        text = Path(txt_path).read_text(encoding="utf-8").strip()
                        os.unlink(txt_path)
                elif self.backend in ("whisper.cpp", "whisper-cli"):
                    bin_name = "whisper-cli" if self.backend == "whisper-cli" else "main"
                    out = subprocess.check_output(
                        [bin_name, "-f", wav, "-m", "models/ggml-tiny.bin", "-l", "en"],
                        stderr=subprocess.DEVNULL, timeout=60
                    )
                    text = out.decode("utf-8", errors="ignore").strip()

                if on_result:
                    on_result(text)
            except Exception as e:
                print(f"Voice input error: {e}")
                if on_result:
                    on_result("")
            finally:
                if wav and os.path.exists(wav):
                    try:
                        os.unlink(wav)
                    except Exception:
                        pass

        threading.Thread(target=_worker, daemon=True).start()
