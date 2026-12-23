import random

class ReactionManager:
    def __init__(self, load_image_func):
        self.load_image = load_image_func
        self.reactions = self._load_all_reactions()

    def _load_all_reactions(self):
        return {
            'click': self.load_image("rockon_pose.png"),
            'double_click': self.load_image("knife_pose.png"),
            'right_click': self.load_image("cleaning_pose.png"),
            'help': self.load_image("help_pose.png"),
            'tail_wag': self.load_image("tail_drag.png"),
            'blink': self.load_image("wink_pose.png"),
            'glitch': self.load_image("error_pose.png"),
            'hover_enter': self.load_image("sitting_swinging.png"),
            'hover_sustained': self.load_image("peeking.png"),
            'hacking': self.load_image("error_pose.png"),
            'system_high': self.load_image("error_pose.png"),
            'terminal': self.load_image("error_pose.png"),
        }

    def get_reaction(self, rtype):
        return self.reactions.get(rtype)

    def get_random_idle(self):
        options = ['tail_wag', 'blink', 'glitch', 'hacking']
        return random.choice(options)

    def get_pose_list(self, base_img):
        return [base_img,
                self.reactions.get('tail_wag', base_img),
                self.reactions.get('blink', base_img),
                self.reactions.get('hover_sustained', base_img)]
