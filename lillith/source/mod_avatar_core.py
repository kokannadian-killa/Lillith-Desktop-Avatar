import tkinter as tk
from PIL import Image, ImageTk
import random
import threading
import time
from reactions import ReactionManager
from tray import TrayManager
from system_monitor import SystemMonitor
from utils import safe_call, setup_logging

logger = setup_logging()

class CyberDemonAvatar:
    def __init__(self, root, config):
        self.root = root
        self.config = config
        self.image_folder = "."
        logger.info("Cyber-Demon Avatar starting...")

        self.base_img = safe_call(self.load_image, config.get('base_pose', 'avatar.png')) or Image.new("RGBA", (260, 360), (0,0,0,0))
        self.reaction_manager = ReactionManager(self.load_image)
        self.reaction_images = self.reaction_manager.reactions
        self.pose_list = self.reaction_manager.get_pose_list(self.base_img)

        self.current_photo = ImageTk.PhotoImage(self.base_img)
        self.label = tk.Label(root, image=self.current_photo, bg='black')
        self.label.pack()

        self.angle = 0.0
        self.x_shift = 0
        self.y_shift = 0
        self.scale_factor = 1.0
        self.idle_delay = int(config.get('idle_delay', 195))
        self.is_reacting = False
        self.reaction_timer = None
        self.hover_phase = 0
        self.current_pose_index = 0
        self.jiggle_intensity = float(config.get('jiggle_intensity', 0.9))

        self.setup_bindings()
        self.start_all_systems()

    def load_image(self, filename):
        try:
            return Image.open(f"{self.image_folder}/{filename}").convert("RGBA")
        except Exception as e:
            logger.warning(f"Missing image {filename}: {e}")
            return Image.new("RGBA", (260, 360), (0,0,0,0))

    def setup_bindings(self):
        bindings = {
            "<Button-1>": lambda e: self.trigger_reaction('click'),
            "<Double-Button-1>": lambda e: self.trigger_reaction('double_click', 1700),
            "<Button-3>": lambda e: self.trigger_reaction('right_click'),
            "<Button-2>": lambda e: self.trigger_reaction('help'),
            "<Enter>": self.on_hover_enter,
            "<Leave>": self.on_hover_leave,
            "<Motion>": self.on_hover_motion,
            "<B1-Motion>": self.drag
        }
        for event, handler in bindings.items():
            self.label.bind(event, handler)
        self.root.bind("<Key>", self.keyboard)

    def subtle_variation(self, boost=1.0):
        if self.is_reacting and self.hover_phase == 0: return
        self.angle = random.uniform(-1.4*boost, 1.4*boost)
        self.x_shift = random.randint(-3, 3)
        self.y_shift = random.randint(-3, 3)
        self.scale_factor = 1.0 + random.uniform(-0.014*boost, 0.016*boost)

    def jiggle_variation(self):
        jig = random.uniform(-self.jiggle_intensity, self.jiggle_intensity)
        self.x_shift += int(jig * 0.7)
        self.y_shift += int(jig * 0.5)
        self.angle += jig * 0.35

    def apply_transform(self, source_img):
        img = source_img.copy()
        w, h = img.size
        self.jiggle_variation()
        if abs(self.angle) > 0.3:
            img = img.rotate(self.angle, resample=Image.BICUBIC, expand=False)
        new_w = int(w * self.scale_factor)
        new_h = int(h * self.scale_factor)
        img = img.resize((new_w, new_h), Image.LANCZOS)
        final = Image.new("RGBA", (w, h), (0,0,0,0))
        final.paste(img, (self.x_shift, self.y_shift), img)
        return final

    def animate_idle(self):
        boost = 1.3 if self.hover_phase == 2 else 1.0
        self.subtle_variation(boost)
        base = self.reaction_images.get('hover_sustained' if self.hover_phase == 2 else None,
                                       self.pose_list[self.current_pose_index])
        transformed = self.apply_transform(base)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        self.root.after(self.idle_delay, self.animate_idle)

    def trigger_reaction(self, rtype, duration=1400):
        img = self.reaction_manager.get_reaction(rtype)
        if not img: return
        self.is_reacting = True
        self.subtle_variation(1.4)
        transformed = self.apply_transform(img)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.reaction_timer = self.root.after(duration, self.end_reaction)

    def end_reaction(self):
        self.is_reacting = False

    # Hover, Keyboard, Drag, Jiggle, Random, Cycle, etc. - same clean code as before

    def start_all_systems(self):
        safe_call(self.animate_idle)
        safe_call(self.schedule_random_idle)
        safe_call(self.schedule_pose_cycle)
        SystemMonitor(self, self.config).monitor()
        self.jiggle_loop()
        TrayManager(self, self.image_folder).create_tray()

    def jiggle_loop(self):
        def loop():
            while True:
                time.sleep(0.11)
        threading.Thread(target=loop, daemon=True).start()

    # ... (all other methods from previous version: on_hover_*, keyboard, drag, schedule_*, cycle_pose, quit_app, etc.)
    # They are unchanged - just copy from last response if needed.
