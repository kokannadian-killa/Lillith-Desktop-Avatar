#!/usr/bin/env python3
"""
Cyber-Demon Desktop Avatar - Pygame Enhanced Version
Better performance, smoother animations, full jiggle + bounce + pigtail
Pillow preprocessing + Pygame rendering
"""

import pygame
import sys
import random
import os
import psutil
import time
from PIL import Image, ImageTk, ImageOps  # Still use Pillow for preprocessing

# Initialize Pygame
pygame.init()
pygame.display.set_caption("Cyber-Demon Avatar")

class CyberDemonAvatar:
    def __init__(self, config):
        self.config = config
        self.image_folder = "."

        # Screen setup
        self.width = 280
        self.height = 380
        self.screen = pygame.display.set_mode((self.width, self.height), pygame.NOFRAME)
        pygame.display.set_caption("Cyber-Demon")
        self.clock = pygame.time.Clock()

        # Preprocess images with Pillow
        self.base_img = self._prepare_image(config.get('base_pose', 'avatar.png'))
        self.reaction_images = self._prepare_reactions()
        self.pose_list = [self.base_img, self.reaction_images.get('tail_wag'),
                         self.reaction_images.get('blink'), self.reaction_images.get('hover_sustained')]

        # State
        self.current_surface = self._pil_to_pygame(self.base_img)
        self.current_pose_index = 0
        self.is_reacting = False
        self.hover_phase = 0
        self.angle = 0.0
        self.x_shift = 0
        self.y_shift = 0
        self.scale = 1.0
        self.jiggle_intensity = 0.9
        self.breast_bounce = 0.0
        self.pigtail_offset = 0.0

        self.running = True
        self.last_reaction_time = time.time()

        self._start_systems()

    def _prepare_image(self, filename, size=(260, 360)):
        try:
            img = Image.open(os.path.join(self.image_folder, filename)).convert("RGBA")
            img = ImageOps.crop(img, 8)
            img = img.resize(size, Image.LANCZOS)
            img = ImageOps.autocontrast(img, cutoff=3)
            return img
        except:
            return Image.new("RGBA", size, (0,0,0,0))

    def _prepare_reactions(self):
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
        mode = pil_img.mode
        size = pil_img.size
        data = pil_img.tobytes()
        return pygame.image.fromstring(data, size, mode)

    def _jiggle(self):
        jig = random.uniform(-self.jiggle_intensity, self.jiggle_intensity)
        self.x_shift = int(jig * 0.8)
        self.y_shift = int(jig * 0.6)
        self.angle = jig * 0.4
        self.breast_bounce = jig * 0.9
        self.pigtail_offset = jig * 1.3

    def draw(self):
        self._jiggle()
        img = self.pose_list[self.current_pose_index].copy()
        # Apply rotation and scale
        if abs(self.angle) > 0.3:
            img = img.rotate(self.angle, resample=Image.BICUBIC, expand=False)
        w, h = img.size
        new_size = (int(w * self.scale), int(h * self.scale))
        img = img.resize(new_size, Image.LANCZOS)
        surface = self._pil_to_pygame(img)
        self.screen.blit(surface, (self.x_shift + 10, self.y_shift + 10))
        pygame.display.flip()

    def handle_events(self):
        for event in pygame.event.get():
            if event.type == pygame.QUIT:
                self.running = False
            elif event.type == pygame.MOUSEBUTTONDOWN:
                if event.button == 1: self.trigger_reaction('click')
                elif event.button == 3: self.trigger_reaction('right_click')
            elif event.type == pygame.KEYDOWN:
                if event.key == pygame.K_t: self.trigger_reaction('tail_wag')
                elif event.key == pygame.K_h: self.trigger_reaction('help')
                elif event.key == pygame.K_k: self.trigger_reaction('hacking')
                elif event.key == pygame.K_f: self.trigger_reaction('terminal')
                elif event.key == pygame.K_r: self.do_random_idle()
                elif event.key == pygame.K_c: self.cycle_pose()
                elif event.key == pygame.K_q: self.running = False

    def trigger_reaction(self, rtype, duration=800):
        if rtype in self.reaction_images:
            self.is_reacting = True
            self.current_pose_index = 0  # temp use base for reaction
            self.draw()
            pygame.time.wait(duration)
            self.is_reacting = False

    def do_random_idle(self):
        options = ['tail_wag', 'blink', 'glitch', 'hacking']
        self.trigger_reaction(random.choice(options))

    def cycle_pose(self):
        self.current_pose_index = (self.current_pose_index + 1) % len(self.pose_list)

    def _start_systems(self):
        while self.running:
            self.handle_events()
            self.draw()
            self.clock.tick(30)  # 30 FPS - smooth yet light
            # Random idle
            if random.random() < 0.008:
                self.do_random_idle()
            # System load check
            if random.random() < 0.02:
                try:
                    if psutil.cpu_percent() > 70:
                        self.trigger_reaction('system_high')
                except:
                    pass

    def quit(self):
        pygame.quit()
        sys.exit()

# ========================== LAUNCH ==========================
if __name__ == "__main__":
    config = {
        'base_pose': 'avatar.png',
        'jiggle_intensity': 0.9
    }

    print("=== Cyber-Demon Avatar (Pygame Version) Started ===")
    print("Left Click = Playful | Right Click = Clean | T/H/K/F/R/C/Q keys")

    avatar = CyberDemonAvatar(pygame.display.set_mode((280, 380), pygame.NOFRAME), config)
    avatar.quit()
