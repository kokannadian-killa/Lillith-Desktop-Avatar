from utils import safe_call

def load_config():
    config = {
        'base_pose': 'avatar.png',
        'idle_delay': 195,
        'cycle_interval': 15000,
        'alpha': 0.93,
        'window_size': '250x360+80+60',
        'cpu_threshold': 72,
        'jiggle_intensity': 0.9
    }

    try:
        if os.path.exists('config.ini'):
            with open('config.ini') as f:
                for line in f:
                    if '=' in line:
                        k, v = [x.strip() for x in line.split('=', 1)]
                        if k in config:
                            if isinstance(config[k], int):
                                config[k] = int(v)
                            elif isinstance(config[k], float):
                                config[k] = float(v)
                            else:
                                config[k] = v
    except:
        pass
    return config
