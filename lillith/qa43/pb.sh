cd /workspace/lillith/wt-b43
rm -rf /workspace/lillith/qa43/pb-out; mkdir -p /workspace/lillith/qa43/pb-out
flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/user_import.py --input /workspace/lillith/setup-build/smoke.mp4 --out /workspace/lillith/qa43/pb-out --json-progress --matte isnet --model /workspace/lillith/matte-dl/isnet-anime.onnx --threads 2
echo PB $?
