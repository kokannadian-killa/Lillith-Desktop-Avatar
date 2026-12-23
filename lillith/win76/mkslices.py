#!/usr/bin/env python3
"""Write slices-init.iss from out/Lillith-Setup-N.bin (or from a SHA256SUMS file)."""
import hashlib, os, sys, re
out = sys.argv[1] if len(sys.argv) > 1 else 'out'
rows = []
sums = os.path.join(out, 'SHA256SUMS.txt') if len(sys.argv) > 2 and sys.argv[2] == '--sums' else None
n = 1
while True:
    name = f'Lillith-Setup-{n}.bin'
    p = os.path.join(out, name)
    if not os.path.exists(p): break
    if sums:
        h = [l.split()[0] for l in open(sums) if l.split()[1] == name][0]
    else:
        d = hashlib.sha256()
        with open(p, 'rb') as f:
            for b in iter(lambda: f.read(1 << 22), b''): d.update(b)
        h = d.hexdigest()
    rows.append((name, h, os.path.getsize(p))); n += 1
assert rows, 'no slices'
with open('slices-init.iss', 'w') as f:
    f.write('procedure InitSlices();\nbegin\n  SetArrayLength(Slices, %d);\n' % len(rows))
    for i, (nm, h, sz) in enumerate(rows):
        f.write(f"  Slices[{i}].Name := '{nm}'; Slices[{i}].Hash := '{h}'; Slices[{i}].Size := {sz};\n")
    f.write('end;\n')
for r in rows: print(*r)
