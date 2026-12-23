"""
Speech-to-Text (offline) via OpenAI Whisper (local model).

Requires:
  pip install openai-whisper
  pip install sounddevice
  (or: pip install faster-whisper for better performance on CPU)

Falls back to a simple prompt if Whisper is not installed.
"""

import io
import queue
import threading
from typing import Optional

from .. import logger as log
from ..config import get as cfg_get

try:
    import numpy as np
    import sounddevice as sd
    _SD = True
except ImportError:
    _SD = False

try:
    import whisper as _whisper_mod
    _WHISPER = True
except ImportError:
    _WHISPER = False


class SpeechToText:
    """
    Offline speech-to-text using local Whisper model.

    Usage:
        stt = SpeechToText()
        text = stt.listen_once()   # blocks until silence detected
    """

    def __init__(self, model_size: Optional[str] = None) -> None:
        self._model_size = model_size or cfg_get("voice.stt_model") or "base.en"
        self._model = None
        self._sample_rate = 16000   # Whisper requires 16 kHz
        self._silence_threshold = 0.01
        self._silence_duration = 1.5  # seconds of silence to end recording

    def _load_model(self):
        if self._model is None:
            if not _WHISPER:
                raise RuntimeError(
                    "Whisper not installed. Run: pip install openai-whisper"
                )
            log.info(f"Loading Whisper model: {self._model_size}")
            self._model = _whisper_mod.load_model(self._model_size)
            log.info("Whisper model loaded.")
        return self._model

    def listen_once(self, timeout: float = 30.0) -> Optional[str]:
        """
        Record audio until silence, then transcribe.
        Returns transcribed text or None on failure.
        """
        if not _SD:
            log.warning("sounddevice not installed. Cannot record audio.")
            return None

        try:
            model = self._load_model()
        except RuntimeError as exc:
            log.error(str(exc))
            return None

        log.info("Listening for speech…")
        frames: list = []
        silence_frames = 0
        silence_limit = int(self._silence_duration * self._sample_rate / 512)
        recording = threading.Event()
        recording.set()

        def _callback(indata, frame_count, time_info, status):
            nonlocal silence_frames
            if not recording.is_set():
                raise sd.CallbackStop()
            audio = indata.copy()
            rms = float(np.sqrt(np.mean(audio ** 2)))
            frames.append(audio)
            if rms < self._silence_threshold:
                silence_frames += 1
                if silence_frames >= silence_limit and len(frames) > 20:
                    recording.clear()
                    raise sd.CallbackStop()
            else:
                silence_frames = 0

        device = cfg_get("voice.input_device")
        try:
            with sd.InputStream(
                samplerate=self._sample_rate,
                channels=1,
                dtype="float32",
                blocksize=512,
                device=device,
                callback=_callback,
            ):
                recording.wait(timeout=timeout)
        except Exception as exc:
            log.error(f"Audio recording error: {exc}")
            return None

        if not frames:
            return None

        audio_data = np.concatenate(frames, axis=0).flatten()
        log.info(f"Recorded {len(audio_data) / self._sample_rate:.1f}s of audio. Transcribing…")

        try:
            result = model.transcribe(audio_data, language="en", fp16=False)
            text = result.get("text", "").strip()
            log.info(f"STT result: {text!r}")
            return text if text else None
        except Exception as exc:
            log.error(f"Transcription error: {exc}")
            return None

    def is_available(self) -> bool:
        return _SD and _WHISPER
