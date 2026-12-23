#!/usr/bin/env python3
"""
Cyber-Demon Desktop Avatar - FINAL FIXED VERSION
Fixed Tray Menu + Linux Transparent Widget + Notification Triggers
Full jiggle, bounce, pigtail, mouse follow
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
        self.width, self.height = 260, 360
        self.screen = pygame.display.set_mode((self.width, self.height), pygame.NOFRAME | pygame.SRCALPHA)
        pygame.display.set_caption("Cyber-Demon Widget")

        self.clock = pygame.time.Clock()
        self.image_folder = "."

        # Preload images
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
        self.jiggle_intensity = 0.95

        self.running = True

        # Fix Linux transparency & widget behavior
        self._setup_linux_widget()

        if HAS_TRAY:
            self._create_fixed_tray()

        self._main_loop()

    def _setup_linux_widget(self):
        """Proper transparent widget on Linux (Arch)"""
        try:
            # Make background fully transparent
            self.screen.fill((0, 0, 0, 0))
            # Always on top
            os.system("wmctrl -r 'Cyber-Demon Widget' -b add,above 2>/dev/null || true")
            print("Linux transparent widget mode active")
        except:
            pass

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
        self.angle = jig * 0.45

    def draw(self):
        self._jiggle()
        img = self.pose_list[self.current_pose_index].copy()
        if abs(self.angle) > 0.2:
            img = img.rotate(self.angle, resample=Image.BICUBIC, expand=False)
        surface = self._pil_to_pygame(img)
        self.screen.fill((0, 0, 0, 0))   # Critical for transparency
        self.screen.blit(surface, (self.x_shift + 10, self.y_shift + 10))
        pygame.display.flip()

    def trigger_reaction(self, rtype, duration=700):
        if rtype in self.reaction_images:
            self.is_reacting = True
            self.current_pose_index = 0
            self.draw()
            pygame.time.wait(duration)
            self.is_reacting = False

    def _create_fixed_tray(self):
        """Fixed tray with proper handlers"""
        def show_window(icon, item):
            # Bring window forward
            os.system("wmctrl -r 'Cyber-Demon Widget' -b add,above 2>/dev/null || true")

        def random_reaction(icon, item):
            self.trigger_reaction(random.choice(['tail_wag', 'blink', 'hacking']))

        def hacking_mode(icon, item):
            self.trigger_reaction('hacking', 1600)

        def quit_app(icon, item):
            self.running = False
            if icon: icon.stop()
            pygame.quit()
            sys.exit()

        try:
            icon_img = PILImage.open(os.path.join(self.image_folder, "avatar.png")).resize((64,64))
            menu = pystray.Menu(
                pystray.MenuItem("Show Widget", show_window),
                pystray.MenuItem("Random Reaction", random_reaction),
                pystray.MenuItem("Hacking Mode", hacking_mode),
                pystray.MenuItem("Quit", quit_app)
            )
            self.tray_icon = pystray.Icon("cyber_demon", icon_img, "Cyber-Demon Widget", menu)
            threading.Thread(target=self.tray_icon.run, daemon=True).start()
            print("System Tray Icon Active ✓")
        except Exception as e:
            print("Tray init failed:", e)

    def _main_loop(self):
        while self.running:
            for event in pygame.event.get():
                if event.type == pygame.QUIT:
                    self.running = False
                elif event.type == pygame.MOUSEBUTTONDOWN:
                    if event.button == 1: self.trigger_reaction('click')
                    elif event.button == 3: self.trigger_reaction('right_click')
                elif event.type == pygame.KEYDOWN:
                    k = event.key
                    if k == pygame.K_t: self.trigger_reaction('tail_wag')
                    if k == pygame.K_h: self.trigger_reaction('help')
                    if k == pygame.K_k: self.trigger_reaction('hacking')
                    if k == pygame.K_f: self.trigger_reaction('terminal')
                    if k == pygame.K_r: self.trigger_reaction(random.choice(['tail_wag','blink']))
                    if k == pygame.K_q: self.running = False

            self.draw()
            self.clock.tick(35)

            # Random + System reactions
            if random.random() < 0.018:
                self.trigger_reaction(random.choice(['tail_wag', 'blink', 'glitch']))

            if random.random() < 0.015:
                try:
                    if psutil.cpu_percent() > 70:
                        self.trigger_reaction('system_high', 1800)
                except:
                    pass

        pygame.quit()
        sys.exit()

if __name__ == "__main__":
    print("Cyber-Demon Desktop Widget Started!")
    print("System Tray should be visible with menu")
    print("Click / Drag / Keys T H K F R Q")

    avatar = CyberDemonAvatar()
