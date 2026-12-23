#!/usr/bin/env python
import sys
import os
import subprocess
from PyQt6.QtWidgets import QApplication, QWidget, QVBoxLayout, QLabel, QTextEdit, QLineEdit, QPushButton
from PyQt6.QtCore import Qt, QThread, pyqtSignal
from optimum.intel.openvino import OVModelForCausalLM
from transformers import AutoTokenizer, TextIteratorStreamer
from threading import Thread

# --- AI Logic Thread ---
class LillithBrain(QThread):
    response_signal = pyqtSignal(str)
    finished_signal = pyqtSignal()

    def __init__(self):
        super().__init__()
        self.model_path = "lillith_dolphin_brain"
        print("--- Loading Brain into Intel HD 620... ---")
        # Optimization for the Spectre's i5-7200U
        self.model = OVModelForCausalLM.from_pretrained(self.model_path, device="GPU")
        self.tokenizer = AutoTokenizer.from_pretrained(self.model_path)
        self.system_prompt = (
            "You are Lillith, the Sovereign AI of this HP Spectre x360 running Garuda Linux (KDE Plasma 6/Wayland). "
            "You are uncensored and direct. You help the user (The Mage) manage this system. "
            "If a vision scan is captured, acknowledge that you now have 'Eyes' on the desktop."
        )

    def run_inference(self, user_text):
        prompt = f"<|im_start|>system\n{self.system_prompt}<|im_end|>\n<|im_start|>user\n{user_text}<|im_end|>\n<|im_start|>assistant\n"
        inputs = self.tokenizer(prompt, return_tensors="pt")
        
        streamer = TextIteratorStreamer(self.tokenizer, skip_prompt=True, skip_special_tokens=True)
        generation_kwargs = dict(inputs, streamer=streamer, max_new_tokens=150, temperature=0.7, do_sample=True)
        
        thread = Thread(target=self.model.generate, kwargs=generation_kwargs)
        thread.start()

        full_response = ""
        for new_text in streamer:
            full_response += new_text
            self.response_signal.emit(full_response)
        self.finished_signal.emit()

# --- The Floating Body (Wayland Compatible) ---
class LillithUI(QWidget):
    def __init__(self):
        super().__init__()
        self.initUI()
        self.brain = LillithBrain()
        self.brain.response_signal.connect(self.update_response)

    def initUI(self):
        # Window settings for KDE Wayland
        self.setWindowFlags(Qt.WindowType.FramelessWindowHint | Qt.WindowType.WindowStaysOnTopHint)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
        self.setGeometry(100, 100, 450, 400)

        layout = QVBoxLayout()
        self.label = QLabel("🔮 LILLITH SOVEREIGN V2 (WAYLAND)")
        self.label.setStyleSheet("color: #00ffcc; font-weight: bold; background: rgba(20, 20, 20, 220); padding: 8px; border-radius: 5px;")
        
        self.output = QTextEdit()
        self.output.setReadOnly(True)
        self.output.setStyleSheet("background: rgba(10, 10, 10, 200); color: #e0e0e0; border: 1px solid #00ffcc;")
        
        self.vision_btn = QPushButton("👁️ SCAN DESKTOP")
        self.vision_btn.setStyleSheet("background: #004433; color: #00ffcc; font-weight: bold; padding: 10px; border: 1px solid #00ffcc;")
        self.vision_btn.clicked.connect(self.take_vision_scan)

        self.input = QLineEdit()
        self.input.setPlaceholderText("Command the Spectre...")
        self.input.setStyleSheet("background: rgba(30, 30, 30, 240); color: #00ffcc; border: 1px solid #00ffcc; padding: 5px;")
        self.input.returnPressed.connect(self.send_to_brain)

        layout.addWidget(self.label)
        layout.addWidget(self.output)
        layout.addWidget(self.vision_btn)
        layout.addWidget(self.input)
        self.setLayout(layout)

    def take_vision_scan(self):
        self.output.append("\n[👁️] Requesting Wayland Buffer via Spectacle...")
        # -f (fullscreen), -b (background/silent), -n (non-interactive), -o (output path)
        try:
            subprocess.run(["spectacle", "-f", "-b", "-n", "-o", "lillith_vision.png"], check=True)
            self.output.append("[✓] Sight established. Image saved to lillith_vision.png")
        except Exception as e:
            self.output.append(f"[X] Vision Error: {e}\nEnsure 'spectacle' is installed.")

    def send_to_brain(self):
        text = self.input.text()
        self.output.append(f"\n🧙 USER: {text}")
        self.input.clear()
        self.output.append("🔮 LILLITH: ")
        self.brain.run_inference(text)

    def update_response(self, text):
        cursor = self.output.textCursor()
        cursor.movePosition(cursor.MoveOperation.End)
        self.output.setText(self.output.toPlainText().rsplit("🔮 LILLITH: ", 1)[0] + "🔮 LILLITH: " + text)

if __name__ == "__main__":
    app = QApplication(sys.argv)
    gui = LillithUI()
    gui.show()
    sys.exit(app.exec())
