#!/usr/bin/env python3
"""
Cyber-Demon Desktop Avatar - Modular Edition
Arch Linux + Fish Terminal Ready
"""

import tkinter as tk
import os
from config import load_config
from avatar_core import CyberDemonAvatar

if __name__ == "__main__":
    config = load_config()

    print("=== Cyber-Demon Avatar (Modular) Started ===")
    print("Keys: T=tail, H=help, K=hacking, F=fish-terminal, R=random, C=cycle, Q=quit")

    root = tk.Tk()
    root.geometry(config.get('window_size', '250x360+80+60'))

    avatar = CyberDemonAvatar(root, config)
    root.mainloop()
