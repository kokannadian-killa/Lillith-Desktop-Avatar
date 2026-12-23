#!/usr/bin/env python3
"""
Cyber-Demon Desktop Avatar - FINAL ALL-IN-ONE
Pygame Graphics + Working System Tray + Full Jiggle/Bounce + Transparency
"""

import pygame
import sys
import random
import os
import psutil
import time
import threading
from PIL import Image, ImageOps

try:
    import pystray
    from PIL import Image as PILImage
    HAS_TRAY = True
except ImportError:
    HAS_TRAY = False

class CyberDemonAvatar:
    def __init__(self):
        pygame.init()
        self.width, self.height = 280, 380
        self.screen = pygame.display.set_mode((self.width, self.height), pygame.NOFRAME)
        pygame.display.set_caption("Cyber-Demon")

        self.clock = pygame.time.Clock()
        self.image_folder = "."

        # Load images with Pillow preprocessing
        self.base_img = self._prepare_image("avatar.png")
        self.reaction_images = self._load_reactions()
        self.pose_list = [self.base_img, self.reaction_images.get('tail_wag'),
                         self.reaction_images.get('blink'), self.reaction_images.get('hover_sustained')]

        self.current_surface = self._pil_to_pygame(self.base_img)
        self.current_pose_index = 0
        self.is_reacting = False
        self.hover_phase = 0
        self.angle = 0.0
        self.x_shift = 0
        self.y_shift = 0
        self.jiggle_intensity = 0.9

        self.running = True
        self.tray_icon = None

        if HAS_TRAY:
            self._create_tray()

        self._main_loop()

    def _prepare_image(self, filename, size=(260, 360)):
        try:
            img = Image.open(os.path.join(self.image_folder, filename)).convert("RGBA")
            img = ImageOps.crop(img, 8)
            img = img.resize(size, Image.LANCZOS)
            img = ImageOps.autocontrast(img, cutoff=3)
            return img
        except:
            return Image.new("RGBA", size, (0,0,0,0))

    def _load_reactions(self):
        files = {
            'click': 'rockon_pose.png', 'double_click': 'knife_pose.png',
            'right_click': 'cleaning_pose.png', 'help': 'help_pose.png',
            'tail_wag': 'tail_drag.png', 'blink': 'wink_pose.png',
            'glitch': 'error_pose.png', 'hover_enter': 'sitting_swinging.png',
            'hover_sustained': 'peeking.png', 'hacking': 'error_pose.png',
            'system_high': 'error_pose.png', 'terminal': 'error_pose.png',
            'mouse_follow': 'tail_drag.png'
        }
        return {k: self._prepare_image(v) for k, v in files.items()}

    def _pil_to_pygame(self, pil_img):
        return pygame.image.fromstring(pil_img.tobytes(), pil_img.size, pil_img.mode)

    def _jiggle(self):
        jig = random.uniform(-self.jiggle_intensity, self.jiggle_intensity)
        self.x_shift = int(jig * 0.8)
        self.y_shift = int(jig * 0.6)
        self.angle = jig * 0.4

    def draw(self):
        self._jiggle()
        img = self.pose_list[self.current_pose_index].copy()
        if abs(self.angle) > 0.2:
            img = img.rotate(self.angle, resample=Image.BICUBIC, expand=False)
        surface = self._pil_to_pygame(img)
        self.screen.blit(surface, (self.x_shift + 10, self.y_shift + 10))
        pygame.display.flip()

    def trigger_reaction(self, rtype, duration=600):
        if rtype in self.reaction_images:
            self.is_reacting = True
            old = self.current_pose_index
            self.current_pose_index = 0
            self.draw()
            pygame.time.wait(duration)
            self.current_pose_index = old
            self.is_reacting = False

    def _create_tray(self):
        def quit_app(icon, item):
            self.running = False
            if icon: icon.stop()
            pygame.quit()
            sys.exit()

        try:
            icon_img = PILImage.open(os.path.join(self.image_folder, "avatar.png")).resize((64,64))
            menu = pystray.Menu(
                pystray.MenuItem("Show/Hide", lambda: None),  # Placeholder
                pystray.MenuItem("Random", lambda: self.trigger_reaction('tail_wag')),
                pystray.MenuItem("Hacking", lambda: self.trigger_reaction('hacking')),
                pystray.MenuItem("Quit", quit_app)
            )
            self.tray_icon = pystray.Icon("cyber_demon", icon_img, "Cyber-Demon", menu)
            threading.Thread(target=self.tray_icon.run, daemon=True).start()
        except Exception as e:
            print("Tray failed:", e)

    def _main_loop(self):
        while self.running:
            for event in pygame.event.get():
                if event.type == pygame.QUIT:
                    self.running = False
                elif event.type == pygame.MOUSEBUTTONDOWN:
                    if event.button == 1: self.trigger_reaction('click')
                    elif event.button == 3: self.trigger_reaction('right_click')
                elif event.type == pygame.KEYDOWN:
                    if event.key == pygame.K_t: self.trigger_reaction('tail_wag')
                    if event.key == pygame.K_h: self.trigger_reaction('help')
                    if event.key == pygame.K_k: self.trigger_reaction('hacking')
                    if event.key == pygame.K_f: self.trigger_reaction('terminal')
                    if event.key == pygame.K_r: self.trigger_reaction(random.choice(['tail_wag','blink']))
                    if event.key == pygame.K_q: self.running = False

            self.draw()
            self.clock.tick(35)  # Smooth & light

            # Random idle + system reaction
            if random.random() < 0.012:
                self.trigger_reaction(random.choice(['tail_wag', 'blink', 'glitch']))

        pygame.quit()
        sys.exit()

# ========================== RUN ==========================
if __name__ == "__main__":
    print("Cyber-Demon Avatar Started!")
    print("Tray icon should appear in system tray")
    print("Left click / Right click / Keys T H K F R Q")

    avatar = CyberDemonAvatar()
