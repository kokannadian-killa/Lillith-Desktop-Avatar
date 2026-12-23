#!/usr/bin/env python3
"""Resolve manifest.json/.toml merge conflicts where both sides only ADD keys to the same clip: keep both sides."""
import re, sys, json, tomllib
for p in sys.argv[1:]:
    s = open(p).read()
    pat = re.compile(r'^<<<<<<< [^\n]*\n(.*?)^=======\n(.*?)^>>>>>>> [^\n]*\n', re.S | re.M)
    def fix(m):
        a, b = m.group(1), m.group(2)
        if p.endswith('.json'):
            return a.rstrip('\n') + ',\n' + b
        return a + b
    s, n = pat.subn(fix, s)
    assert '<<<<<<<' not in s and '>>>>>>>' not in s
    (json.loads if p.endswith('.json') else tomllib.loads)(s)
    open(p, 'w').write(s); print(p, 'resolved', n)
