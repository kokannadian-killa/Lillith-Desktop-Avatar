cd /workspace/lillith/idle1_work
bash base.sh after2
cd /workspace/lillith/wt-polish-idle1
python3 /workspace/lillith/idle1_work/mreg.py assets/generated /workspace/lillith/idle1_work/mreg_after2.json $C > /workspace/lillith/idle1_work/mreg_after2.txt 2>&1
mkdir -p /workspace/lillith/idle1_work/rgcache
RG_CACHE=/workspace/lillith/idle1_work/rgcache python3 tools/matte-clean/regress.py --base cbc86d3 --report /workspace/lillith/idle1_work/regress_after2.json $(for c in $C; do echo assets/generated/$c; done) > /workspace/lillith/idle1_work/regress_after2.txt 2>&1
echo DONE > /workspace/lillith/idle1_work/qa2.done
