import threading
try:
    import pystray
    from PIL import Image as PILImage
    HAS_TRAY = True
except ImportError:
    HAS_TRAY = False

class TrayManager:
    def __init__(self, avatar, image_folder):
        self.avatar = avatar
        self.image_folder = image_folder
        self.icon = None

    def create_tray(self):
        if not HAS_TRAY:
            return False
        try:
            image = PILImage.open(f"{self.image_folder}/avatar.png").resize((64, 64))
            menu = pystray.Menu(
                pystray.MenuItem("Show/Hide", self.toggle_window),
                pystray.MenuItem("Random Reaction", lambda: self.avatar.do_random_idle()),
                pystray.MenuItem("Hacking Mode", lambda: self.avatar.trigger_reaction('hacking')),
                pystray.MenuItem("Quit", self.quit_app)
            )
            self.icon = pystray.Icon("cyber_demon", image, "Cyber-Demon Avatar", menu)
            threading.Thread(target=self.icon.run, daemon=True).start()
            return True
        except Exception as e:
            print(f"Tray error: {e}")
            return False

    def toggle_window(self):
        try:
            if self.avatar.root.state() == 'withdrawn':
                self.avatar.root.deiconify()
            else:
                self.avatar.root.withdraw()
        except:
            pass

    def quit_app(self):
        try:
            if self.icon:
                self.icon.stop()
        except:
            pass
        self.avatar.root.quit()
