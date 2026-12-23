import sys, json, numpy as np
sys.path.insert(0,'/workspace/lillith/fluid3_work')
from importlib import util
spec=util.spec_from_file_location('scan','/workspace/lillith/fluid3_work/scan.py')
import os
exec(open('/workspace/lillith/fluid3_work/scan.py').read().split('root = sys.argv')[0])
root=sys.argv[1]
for c in sys.argv[2:]:
    j, fr = frames(f'{root}/{c}'); F=[feat(f) for f in fr]; N=len(F)
    d=[diff(F[i],F[(i+1)%N]) for i in range(N)]
    print(c, N, j['fps'], 'durs' if j.get('frame_durations_ms') else '', ' '.join(f'{v:.1f}' for v in d))
