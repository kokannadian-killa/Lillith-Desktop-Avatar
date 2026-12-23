import tkinter as tk
from PIL import Image, ImageTk
import random
import os
import psutil   # pip install psutil (for system load)

class CyberDemonAvatar:
    def __init__(self, root, config):
        self.root = root
        self.config = config
        self.root.title("Cyber-Demon Avatar")
        self.root.configure(bg='black')
        self.root.overrideredirect(True)
        self.root.attributes('-topmost', True)
        self.root.attributes('-alpha', float(config.get('alpha', 0.96)))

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
            # More poses added below
            'system_high': self.load_image("error_pose.png"),      # High CPU
            'sitting_swing': self.load_image("sitting_swinging.png"),
            'cleaning': self.load_image("cleaning_pose.png"),
        }

        # === POSE CYCLING ===
        self.pose_list = [
            self.base_img,
            self.reaction_images.get('tail_wag', self.base_img),
            self.reaction_images.get('blink', self.base_img),
            self.reaction_images.get('sitting_swing', self.base_img),
            self.reaction_images.get('cleaning', self.base_img),
        ]
        self.current_pose_index = 0

        self.current_photo = ImageTk.PhotoImage(self.base_img)
        self.label = tk.Label(root, image=self.current_photo, bg='black')
        self.label.pack()

        # Minimal settings from config
        self.idle_delay = int(config.get('idle_delay', 180))
        self.cycle_interval = int(config.get('cycle_interval', 18000))
        self.is_reacting = False
        self.reaction_timer = None
        self.hover_phase = 0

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
        self.monitor_system_load()   # New: System load reaction

    def load_image(self, filename):
        path = os.path.join(self.image_folder, filename)
        try:
            return Image.open(path).convert("RGBA")
        except:
            return self.base_img if hasattr(self, 'base_img') else Image.new("RGBA", (300,400),(0,0,0,0))

    def subtle_variation(self, boost=1.0):
        if self.is_reacting and self.hover_phase == 0: return
        self.angle = random.uniform(-1.3*boost, 1.3*boost)
        self.x_shift = random.randint(-3, 3)
        self.y_shift = random.randint(-2, 3)
        self.scale_factor = 1.0 + random.uniform(-0.013*boost, 0.015*boost)

    def apply_transform(self, source_img):
        img = source_img.copy()
        w, h = img.size
        if abs(self.angle) > 0.4:
            img = img.rotate(self.angle, resample=Image.BICUBIC, expand=False)
        new_w = int(w * self.scale_factor)
        new_h = int(h * self.scale_factor)
        img = img.resize((new_w, new_h), Image.LANCZOS)
        final = Image.new("RGBA", (w, h), (0,0,0,0))
        final.paste(img, (self.x_shift, self.y_shift), img)
        return final

    def animate_idle(self):
        boost = 1.25 if self.hover_phase == 2 else 1.0
        self.subtle_variation(boost)
        base = self.reaction_images.get('hover_sustained' if self.hover_phase == 2 else None,
                                       self.pose_list[self.current_pose_index])
        transformed = self.apply_transform(base)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        self.root.after(self.idle_delay, self.animate_idle)

    def trigger_reaction(self, rtype, duration=1200):
        if rtype not in self.reaction_images: return
        self.is_reacting = True
        img = self.reaction_images[rtype]
        self.subtle_variation(1.3)
        transformed = self.apply_transform(img)
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.reaction_timer = self.root.after(duration, self.end_reaction)

    def end_reaction(self):
        self.is_reacting = False
        self.subtle_variation()
        transformed = self.apply_transform(self.pose_list[self.current_pose_index])
        self.current_photo = ImageTk.PhotoImage(transformed)
        self.label.config(image=self.current_photo)

    # Hover, Click, Drag, Keyboard (same as before)
    def on_hover_enter(self, e):
        if self.is_reacting: return
        self.hover_phase = 1
        self.trigger_reaction('hover_enter', 850)
        self.root.after(900, lambda: setattr(self, 'hover_phase', 2) if self.hover_phase == 1 else None)

    def on_hover_leave(self, e):
        self.hover_phase = 0
        if self.reaction_timer: self.root.after_cancel(self.reaction_timer)
        self.end_reaction()

    def on_hover_motion(self, e):
        if self.hover_phase == 2 and not self.is_reacting:
            self.x_shift = (e.x - self.label.winfo_width()//2) // 30
            self.y_shift = (e.y - self.label.winfo_height()//2) // 35
            transformed = self.apply_transform(self.reaction_images.get('hover_sustained', self.pose_list[self.current_pose_index]))
            self.current_photo = ImageTk.PhotoImage(transformed)
            self.label.config(image=self.current_photo)

    def on_left_click(self, e): self.trigger_reaction('click', 950)
    def on_double_click(self, e): self.trigger_reaction('double_click', 1650)
    def on_right_click(self, e): self.trigger_reaction('right_click', 1150)
    def on_middle_click(self, e): self.trigger_reaction('help', 1350)

    def keyboard(self, e):
        k = e.keysym.lower()
        if k == 't': self.trigger_reaction('tail_wag')
        elif k == 'h': self.trigger_reaction('help')
        elif k == 'r': self.do_random_idle()
        elif k == 'c': self.cycle_pose()
        elif k == 'q': self.root.quit()

    def drag(self, e):
        x = self.root.winfo_x() + (e.x - self.drag_x)
        y = self.root.winfo_y() + (e.y - self.drag_y)
        self.root.geometry(f"+{x}+{y}")
        self.drag_x = e.x
        self.drag_y = e.y

    # Random Idle + Pose Cycling (same)
    def schedule_random_idle(self):
        if not self.is_reacting and self.hover_phase == 0:
            self.root.after(random.randint(9000, 28000), self.do_random_idle)

    def do_random_idle(self):
        if self.is_reacting or self.hover_phase > 0:
            self.schedule_random_idle()
            return
        chosen = random.choice(['tail_wag', 'blink', 'glitch'])
        self.trigger_reaction(chosen, random.randint(800, 1400))
        self.schedule_random_idle()

    def schedule_pose_cycle(self):
        self.root.after(self.cycle_interval, self.cycle_pose)

    def cycle_pose(self):
        if not self.is_reacting and self.hover_phase == 0:
            self.current_pose_index = (self.current_pose_index + 1) % len(self.pose_list)
        self.schedule_pose_cycle()

    # NEW: System Load Reaction
    def monitor_system_load(self):
        cpu = psutil.cpu_percent(interval=1)
        if cpu > 75 and not self.is_reacting:
            self.trigger_reaction('system_high', 1800)   # Glitch pose when high load
        self.root.after(5000, self.monitor_system_load)  # Check every 5s

# ============== CONFIG FILE + RUN ==============
if __name__ == "__main__":
    # Default config
    config = {
        'base_pose': 'avatar.png',
        'idle_delay': 180,
        'cycle_interval': 16000,   # 16 seconds
        'alpha': 0.95,
        'window_size': '280x420+100+50'   # Smaller window!
    }

    # Load config.ini if exists
    if os.path.exists('config.ini'):
        with open('config.ini') as f:
            for line in f:
                if '=' in line:
                    k, v = line.strip().split('=', 1)
                    config[k.strip()] = v.strip()

    print("Cyber-Demon Avatar Started! (Smaller window + System load reaction)")
    print("Keys: T=tail, H=help, R=random, C=cycle, Q=quit")

    root = tk.Tk()
    root.geometry(config['window_size'])
    avatar = CyberDemonAvatar(root, config)
    root.mainloop()
