import tkinter as tk
from PIL import Image, ImageTk
import random
import os
import psutil
import threading
import time

# Tray + Startup support
try:
    import pystray
    from PIL import Image as PILImage
    HAS_TRAY = True
except ImportError:
    HAS_TRAY = False
    print("pip install pystray pillow for tray icon")

class CyberDemonAvatar:
    def __init__(self, root, config):
        self.root = root
        self.config = config
        self.root.title("Cyber-Demon Avatar")
        self.root.configure(bg='black')
        self.root.overrideredirect(True)
        self.root.attributes('-topmost', True)
        self.root.attributes('-alpha', float(config.get('alpha', 0.95)))

        self.image_folder = "."
        self.base_img = self.load_image(config.get('base_pose', 'avatar.png'))

        self.reaction_images = {
            'click': self.load_image("rockon_pose.png"),
            'double_click': self.load_image("knife_pose.png"),
            'right_click': self.load_image("cleaning_pose.png"),
            'help': self.load_image("help_pose.png"),
            'tail_wag': self.load_image("tail_drag.png"),
            'blink': self.load_image("wink_pose.png"),
            'glitch': self.load_image("error_pose.png"),
            'hover_enter': self.load_image("sitting_swinging.png"),
            'hover_sustained': self.load_image("peeking.png"),
            'hacking': self.load_image("error_pose.png"),      # more hacking style
            'system_high': self.load_image("error_pose.png"),
            'file_unlock': self.load_image("cleaning_pose.png"),  # example
        }

        self.pose_list = [self.base_img, self.reaction_images.get('tail_wag'),
                         self.reaction_images.get('blink'), self.reaction_images.get('hover_sustained')]

        self.current_pose_index = 0
        self.current_photo = ImageTk.PhotoImage(self.base_img)
        self.label = tk.Label(root, image=self.current_photo, bg='black')
        self.label.pack()

        self.angle = 0.0
        self.x_shift = 0
        self.y_shift = 0
        self.scale_factor = 1.0
        self.idle_delay = int(config.get('idle_delay', 190))
        self.is_reacting = False
        self.reaction_timer = None
        self.hover_phase = 0
        self.jiggle_amount = 0.0   # for jiggle effect

        # Bindings
        self.label.bind("<Button-1>", self.on_left_click)
        self.label.bind("<Double-Button-1>", self.on_double_click)
        self.label.bind("<Button-3>", self.on_right_click)
        self.label.bind("<Button-2>", self.on_middle_click)
        self.label.bind("<Enter>", self.on_hover_enter)
        self.label.bind("<Leave>", self.on_hover_leave)
        self.label.bind("<Motion>", self.on_hover_motion)
        self.label.bind("<B1-Motion>", self.drag)
        self.root.bind("<Key>", self.keyboard)

        self.drag_x = 0
        self.drag_y = 0

        self.animate_idle()
        self.schedule_random_idle()
        self.schedule_pose_cycle()
        self.monitor_system_load()
        self.jiggle_thread()   # continuous subtle jiggle

        # Tray
        self.tray_icon = None
        if HAS_TRAY:
            self.create_tray()

    def load_image(self, filename):
        try:
            return Image.open(os.path.join(self.image_folder, filename)).convert("RGBA")
        except:
            return self.base_img if hasattr(self, 'base_img') else Image.new("RGBA", (280, 380), (0,0,0,0))

    def subtle_variation(self, boost=1.0):
        if self.is_reacting and self.hover_phase == 0: return
        self.angle = random.uniform(-1.4*boost, 1.4*boost)
        self.x_shift = random.randint(-3, 3)
        self.y_shift = random.randint(-3, 3)
        self.scale_factor = 1.0 + random.uniform(-0.015*boost, 0.017*boost)

    def jiggle_variation(self):
        """Continuous tiny jiggle on everything"""
        self.jiggle_amount = random.uniform(-0.8, 0.8)
        self.x_shift += int(self.jiggle_amount * 0.6)
        self.y_shift += int(self.jiggle_amount * 0.4)
        self.angle += self.jiggle_amount * 0.3

    def apply_transform(self, source_img):
        img = source_img.copy()
        w, h = img.size
        self.jiggle_variation()   # Jiggle in every frame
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
        if rtype not in self.reaction_images: return
        self.is_reacting = True
        img = self.reaction_images[rtype]
        self.subtle_variation(1.4)
        transformed = self.apply_transform(img)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.reaction_timer = self.root.after(duration, self.end_reaction)

    def end_reaction(self):
        self.is_reacting = False

    # Hover + Motion with jiggle
    def on_hover_enter(self, e):
        if self.is_reacting: return
        self.hover_phase = 1
        self.trigger_reaction('hover_enter', 900)
        self.root.after(950, lambda: setattr(self, 'hover_phase', 2) if self.hover_phase==1 else None)

    def on_hover_leave(self, e):
        self.hover_phase = 0
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.end_reaction()

    def on_hover_motion(self, e):
        if self.hover_phase == 2 and not self.is_reacting:
            self.x_shift = (e.x - self.label.winfo_width()//2) // 25
            self.y_shift = (e.y - self.label.winfo_height()//2) // 30
            transformed = self.apply_transform(self.reaction_images.get('hover_sustained', self.pose_list[self.current_pose_index]))
            self.current_photo = ImageTk.PhotoImage(transformed)
            self.label.config(image=self.current_photo)

    def on_left_click(self, e): self.trigger_reaction('click')
    def on_double_click(self, e): self.trigger_reaction('double_click', 1700)
    def on_right_click(self, e): self.trigger_reaction('right_click')
    def on_middle_click(self, e): self.trigger_reaction('help')

    def keyboard(self, e):
        k = e.keysym.lower()
        if k == 't': self.trigger_reaction('tail_wag')
        elif k == 'h': self.trigger_reaction('help')
        elif k == 'r': self.do_random_idle()
        elif k == 'c': self.cycle_pose()
        elif k == 'k': self.trigger_reaction('hacking', 1600)  # new hacking pose
        elif k == 'q': self.quit_app()

    def drag(self, e):
        x = self.root.winfo_x() + (e.x - self.drag_x)
        y = self.root.winfo_y() + (e.y - self.drag_y)
        self.root.geometry(f"+{x}+{y}")
        self.drag_x = e.x
        self.drag_y = e.y

    # Jiggle Thread (continuous subtle movement)
    def jiggle_thread(self):
        def loop():
            while True:
                if not self.is_reacting:
                    self.root.after(0, lambda: None)  # keep main loop alive
                time.sleep(0.12)  # very light
        threading.Thread(target=loop, daemon=True).start()

    # Rest of methods (random, cycle, system) same as before with jiggle baked in
    def schedule_random_idle(self):
        if not self.is_reacting and self.hover_phase == 0:
            self.root.after(random.randint(8000, 25000), self.do_random_idle)

    def do_random_idle(self):
        if self.is_reacting or self.hover_phase > 0:
            self.schedule_random_idle()
            return
        chosen = random.choice(['tail_wag', 'blink', 'glitch', 'hacking'])
        self.trigger_reaction(chosen, random.randint(900, 1500))
        self.schedule_random_idle()

    def schedule_pose_cycle(self):
        self.root.after(int(self.config.get('cycle_interval', 16000)), self.cycle_pose)

    def cycle_pose(self):
        if not self.is_reacting and self.hover_phase == 0:
            self.current_pose_index = (self.current_pose_index + 1) % len(self.pose_list)
        self.schedule_pose_cycle()

    def monitor_system_load(self):
        try:
            cpu = psutil.cpu_percent(interval=0.5)
            if cpu > 70 and not self.is_reacting:
                self.trigger_reaction('system_high', 2000)
        except:
            pass
        self.root.after(6000, self.monitor_system_load)

    def create_tray(self):
        def quit_app(icon, item):
            self.quit_app()
        image = PILImage.open(os.path.join(self.image_folder, "avatar.png")).resize((64,64))
        menu = pystray.Menu(pystray.MenuItem("Show/Hide", self.toggle_window),
                            pystray.MenuItem("Random", lambda: self.do_random_idle()),
                            pystray.MenuItem("Quit", quit_app))
        self.tray_icon = pystray.Icon("demon", image, "Cyber-Demon", menu)
        threading.Thread(target=self.tray_icon.run, daemon=True).start()

    def toggle_window(self):
        if self.root.state() == 'withdrawn':
            self.root.deiconify()
        else:
            self.root.withdraw()

    def quit_app(self):
        if self.tray_icon: self.tray_icon.stop()
        self.root.quit()

# ============== CONFIG + RUN ==============
if __name__ == "__main__":
    config = {'idle_delay': 190, 'cycle_interval': 15000, 'alpha': 0.94, 'window_size': '260x380+120+60'}
    if os.path.exists('config.ini'):
        with open('config.ini') as f:
            for line in f:
                if '=' in line:
                    k, v = [x.strip() for x in line.split('=',1)]
                    config[k] = v

    print("Cyber-Demon with Jiggle + Tray + Startup + More Reactions")
    print("Keys: T tail, H help, K hacking, R random, C cycle, Q quit")

    root = tk.Tk()
    root.geometry(config['window_size'])
    avatar = CyberDemonAvatar(root, config)
    root.mainloop()
