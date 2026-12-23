import psutil
import random

class SystemMonitor:
    def __init__(self, avatar, config):
        self.avatar = avatar
        self.config = config
        self.cpu_threshold = int(config.get('cpu_threshold', 72))

    def monitor(self):
        try:
            cpu = psutil.cpu_percent(interval=0.5)
            if cpu > self.cpu_threshold and not self.avatar.is_reacting:
                # Advanced: random system reaction
                if random.random() < 0.6:
                    self.avatar.trigger_reaction('system_high', 2100)
                else:
                    self.avatar.trigger_reaction('hacking', 1800)
        except Exception as e:
            print(f"System monitor error: {e}")
        # Schedule next check
        self.avatar.root.after(5500, self.monitor)
