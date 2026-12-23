set -x
cd /workspace/lillith/fluid3_work
python3 metrics.py $(cat clips.txt) > metrics.log 2>&1
cd /workspace/lillith/wt-fluid3
for c in $(cat /workspace/lillith/fluid3_work/clips.txt); do FQA_OUT=/workspace/lillith/fluid3_work/fqa python3 /workspace/lillith/scratch-fringeqa/fringeqa.py fluid3 $c assets/generated/$c; done > /workspace/lillith/fluid3_work/fringeqa.log 2>&1
python3 tools/video-pipeline/qa_all.py --white-edge --mp4 $(for c in $(cat /workspace/lillith/fluid3_work/clips.txt); do echo assets/generated/$c; done) > /workspace/lillith/fluid3_work/whiteedge.log 2>&1; echo "whiteedge exit $?" >> /workspace/lillith/fluid3_work/whiteedge.log
