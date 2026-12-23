set -e
cd /workspace/lillith/idle2_work
export C="idle_tease_jog_in_place idle_tease_hips_huff_stomp idle_tease_ear_cup_bop"
bash base.sh after
cd /workspace/lillith/wt-polish-idle2
python3 /workspace/lillith/idle2_work/mreg.py assets/generated /workspace/lillith/idle2_work/mreg_after.json $C > /workspace/lillith/idle2_work/mreg_after.txt 2>&1
mkdir -p /workspace/lillith/idle2_work/rgcache
RG_CACHE=/workspace/lillith/idle2_work/rgcache python3 tools/matte-clean/regress.py --base 23a1aa1 --report /workspace/lillith/idle2_work/regress_after.json $(for c in $C; do echo assets/generated/$c; done) > /workspace/lillith/idle2_work/regress_after.txt 2>&1
echo DONE > /workspace/lillith/idle2_work/qa_after.done
