#!/bin/bash
S=/workspace/lillith/scratch-flirt
$S/pipe.sh xmas_face_pushin_lipbite /workspace/lillith/assets/source/video/xmas_face_pushin_lipbite/xmas_face_pushin_lipbite_a.mp4 --stop 193 --zmax 3.4 --focus-src 635,112 --target 200,200 --zoom 8,30,70,90 --snap --facing front
$S/pipe.sh xmas_hip_sway_bounce /workspace/lillith/assets/source/video/xmas_hip_sway_bounce/xmas_hip_sway_bounce_a.mp4 --stop 193 --focus-src 635,112 --zoom 0,0,0,0 --snap --facing front
