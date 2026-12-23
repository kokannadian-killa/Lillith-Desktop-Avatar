#!/usr/bin/env python3
"""
Cyber-Demon Desktop Avatar - ALL-IN-ONE FINAL
Built-in Pillow Image Manipulation + Full Jiggle/Bounce + Transparency
Auto-resizes and fixes your PNGs on startup
"""

import tkinter as tk
from PIL import Image, ImageTk, ImageOps, ImageFilter
import random
import os
import psutil
import threading
import time
import logging

logging.basicConfig(filename='cyber_demon.log', level=logging.INFO,
                    format='%(asctime)s - %(levelname)s - %(message)s')
logger = logging.getLogger(__name__)

class CyberDemonAvatar:
    def __init__(self, root, config):
        self.root = root
        self.config = config
        self.image_folder = "."

        # Built-in Image Manipulation
        self.base_img = self._prepare_image(config.get('base_pose', 'avatar.png'))
        self.reaction_images = self._prepare_all_reactions()
        self.pose_list = self._build_pose_list()

        self.current_photo = ImageTk.PhotoImage(self.base_img)
        self.label = tk.Label(root, image=self.current_photo, bg='black')
        self.label.pack()

        # Animation State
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
        self.breast_bounce = 0.0
        self.pigtail_offset = 0.0
        self.drag_x = 0
        self.drag_y = 0

        # Transparency
        self.current_alpha = float(config.get('alpha', 0.94))
        self.target_alpha = self.current_alpha

        self._setup_window()
        self._setup_bindings()
        self._start_all_systems()

    # ====================== PILLOW IMAGE MANIPULATION ======================
    def _prepare_image(self, filename, target_size=(260, 360)):
        """Auto fix, resize, and optimize every image"""
        try:
            img = Image.open(os.path.join(self.image_folder, filename)).convert("RGBA")
            # Auto-crop transparent borders
            img = ImageOps.crop(img, 10)
            # Resize with high quality
            img = img.resize(target_size, Image.LANCZOS)
            # Enhance for better visibility
            img = ImageOps.autocontrast(img, cutoff=2)
            logger.info(f"Prepared image: {filename}")
            return img
        except Exception as e:
            logger.warning(f"Failed to prepare {filename}: {e}")
            return Image.new("RGBA", target_size, (0,0,0,0))

    def _prepare_all_reactions(self):
        reaction_files = {
            'click': 'rockon_pose.png',
            'double_click': 'knife_pose.png',
            'right_click': 'cleaning_pose.png',
            'help': 'help_pose.png',
            'tail_wag': 'tail_drag.png',
            'blink': 'wink_pose.png',
            'glitch': 'error_pose.png',
            'hover_enter': 'sitting_swinging.png',
            'hover_sustained': 'peeking.png',
            'hacking': 'error_pose.png',
            'system_high': 'error_pose.png',
            'terminal': 'error_pose.png',
            'mouse_follow': 'tail_drag.png'
        }
        return {k: self._prepare_image(v) for k, v in reaction_files.items()}

    def _build_pose_list(self):
        return [self.base_img, self.reaction_images.get('tail_wag'),
                self.reaction_images.get('blink'), self.reaction_images.get('hover_sustained')]

    # ====================== WINDOW & TRANSPARENCY ======================
    def _setup_window(self):
        self.root.attributes('-topmost', True)
        self.root.attributes('-alpha', self.current_alpha)
        self.root.configure(bg='black')

    def _fade_alpha(self, target):
        self.target_alpha = max(0.6, min(1.0, target))
        self._apply_alpha_step()

    def _apply_alpha_step(self):
        if abs(self.current_alpha - self.target_alpha) > 0.005:
            self.current_alpha += (self.target_alpha - self.current_alpha) * 0.12
            try:
                self.root.attributes('-alpha', self.current_alpha)
            except:
                pass
            self.root.after(25, self._apply_alpha_step)

    # ====================== ANIMATION & JIGGLE ======================
    def _subtle_variation(self, boost=1.0):
        if self.is_reacting and self.hover_phase == 0: return
        self.angle = random.uniform(-1.4*boost, 1.4*boost)
        self.x_shift = random.randint(-3, 3)
        self.y_shift = random.randint(-3, 3)
        self.scale_factor = 1.0 + random.uniform(-0.014*boost, 0.016*boost)

    def _jiggle_variation(self):
        jig = random.uniform(-self.jiggle_intensity, self.jiggle_intensity)
        self.x_shift += int(jig * 0.7)
        self.y_shift += int(jig * 0.5)
        self.angle += jig * 0.35
        self.breast_bounce = jig * 0.8
        self.pigtail_offset = jig * 1.2

    def _apply_transform(self, source_img):
        img = source_img.copy()
        w, h = img.size
        self._jiggle_variation()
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
        self._subtle_variation(boost)
        base = self.reaction_images.get('hover_sustained' if self.hover_phase == 2 else None,
                                       self.pose_list[self.current_pose_index])
        transformed = self._apply_transform(base)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        self.root.after(self.idle_delay, self.animate_idle)

    def trigger_reaction(self, rtype, duration=1400):
        img = self.reaction_images.get(rtype)
        if not img: return
        self.is_reacting = True
        self._subtle_variation(1.4)
        transformed = self._apply_transform(img)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.reaction_timer = self.root.after(duration, self.end_reaction)

    def end_reaction(self):
        self.is_reacting = False

    # ====================== INTERACTIONS ======================
    def on_hover_enter(self, e):
        if self.is_reacting: return
        self.hover_phase = 1
        self.trigger_reaction('hover_enter', 900)
        self._fade_alpha(0.98)

    def on_hover_leave(self, e):
        self.hover_phase = 0
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.end_reaction()
        self._fade_alpha(float(self.config.get('alpha', 0.94)))

    def on_hover_motion(self, e):
        if self.hover_phase == 2 and not self.is_reacting:
            self.x_shift = (e.x - self.label.winfo_width()//2) // 25
            self.y_shift = (e.y - self.label.winfo_height()//2) // 30
            if random.random() < 0.2:
                self.trigger_reaction('mouse_follow', 500)
            transformed = self._apply_transform(self.reaction_images.get('hover_sustained', self.pose_list[self.current_pose_index]))
            self.current_photo = ImageTk.PhotoImage(transformed)
            self.label.config(image=self.current_photo)

    def keyboard(self, e):
        k = e.keysym.lower()
        if k == 't': self.trigger_reaction('tail_wag')
        elif k == 'h': self.trigger_reaction('help')
        elif k == 'k': self.trigger_reaction('hacking', 1600)
        elif k == 'f': self.trigger_reaction('terminal', 1300)
        elif k == 'r': self.do_random_idle()
        elif k == 'c': self.cycle_pose()
        elif k == 'q': self.quit_app()
        elif k == 'a': self._fade_alpha(0.7)
        elif k == 's': self._fade_alpha(0.98)

    def drag(self, e):
        x = self.root.winfo_x() + (e.x - self.drag_x)
        y = self.root.winfo_y() + (e.y - self.drag_y)
        self.root.geometry(f"+{x}+{y}")
        self.drag_x = e.x
        self.drag_y = e.y

    # ====================== BACKGROUND SYSTEMS ======================
    def jiggle_loop(self):
        def loop():
            while True: time.sleep(0.11)
        threading.Thread(target=loop, daemon=True).start()

    def schedule_random_idle(self):
        if not self.is_reacting and self.hover_phase == 0:
            self.root.after(random.randint(8000, 25000), self.do_random_idle)

    def do_random_idle(self):
        if self.is_reacting or self.hover_phase > 0:
            self.schedule_random_idle()
            return
        options = ['tail_wag', 'blink', 'glitch', 'hacking']
        self.trigger_reaction(random.choice(options))
        self.schedule_random_idle()

    def schedule_pose_cycle(self):
        self.root.after(int(self.config.get('cycle_interval', 15000)), self.cycle_pose)

    def cycle_pose(self):
        if not self.is_reacting and self.hover_phase == 0:
            self.current_pose_index = (self.current_pose_index + 1) % len(self.pose_list)
        self.schedule_pose_cycle()

    def monitor_system_load(self):
        try:
            cpu = psutil.cpu_percent(interval=0.5)
            if cpu > int(self.config.get('cpu_threshold', 72)) and not self.is_reacting:
                self.trigger_reaction('system_high', 2100)
        except:
            pass
        self.root.after(5500, self.monitor_system_load)

    def _start_all_systems(self):
        self.animate_idle()
        self.schedule_random_idle()
        self.schedule_pose_cycle()
        self.monitor_system_load()
        self.jiggle_loop()
        logger.info("Cyber-Demon started with Pillow manipulation + full effects")

    def quit_app(self):
        self.root.quit()


# ========================== LAUNCH ==========================
if __name__ == "__main__":
    config = {
        'base_pose': 'avatar.png',
        'idle_delay': 195,
        'cycle_interval': 15000,
        'alpha': 0.94,
        'window_size': '250x360+80+60',
        'cpu_threshold': 72,
        'jiggle_intensity': 0.9
    }

    if os.path.exists('config.ini'):
        try:
            with open('config.ini') as f:
                for line in f:
                    if '=' in line:
                        k, v = [x.strip() for x in line.split('=', 1)]
                        if k in config:
                            config[k] = type(config.get(k, 0))(v)
        except:
            pass

    print("=== Cyber-Demon Avatar Started ===")
    print("Pillow auto image processing active!")
    print("Keys: T/H/K/F/R/C/Q | A/S transparency")

    root = tk.Tk()
    root.geometry(config['window_size'])
    root.attributes('-topmost', True)
    root.configure(bg='black')

    avatar = CyberDemonAvatar(root, config)
    root.mainloop()
