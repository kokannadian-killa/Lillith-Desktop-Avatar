import sys, os, json, numpy as np
from PIL import Image
sys.path.insert(0, '/workspace/lillith/wt-fluid3/tools/video-pipeline')
import white_edge, pack_mp4
mx = white_edge.FRAME_MAX; print('FRAME_MAX', mx)
for root, clips in (('/workspace/lillith/wt-fluid3/assets/generated', ['arch_back_over_shoulder_long', 'tada_celebrate', 'wall_lean_invisible_long']),
                    ('/workspace/lillith/fluid3_work/base', ['arch_back_over_shoulder_long', 'tada_celebrate', 'wall_lean_invisible_long'])):
    for c in clips:
        d = f'{root}/{c}'; S = np.asarray(Image.open(f'{d}/{c}_sheet.png').convert('RGBA')); N = S.shape[1]//400
        P = [S[:, i*400:(i+1)*400] for i in range(N)]; M = pack_mp4.decode(f'{d}/{c}.mp4', 400, 400)
        bad = []
        for i in range(N):
            pe = int(white_edge.light_edge_mask(P[i]).sum()); pk = int(white_edge.pocket_mask(P[i]).sum()); me = int(white_edge.light_edge_mask(M[i]).sum())
            if pe > mx or pk or me > mx: bad.append((i, pe, pk, me))
        print(root.split('/')[-1], c, N, 'bad(i,png_edge,pocket,mp4_edge):', bad, flush=True)
