cd /workspace/lillith/wt-polish-sev5lon; W=/workspace/lillith/sev5lon_work
C="${C:-lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention}"; tag=$1
python3 $W/an.py assets/generated $C > $W/an_$tag.txt
python3 $W/steps.py assets/generated $W/steps_$tag.json $C > $W/steps_$tag.txt
python3 $W/drop.py assets/generated $C > $W/drop_$tag.txt
for c in $C; do FQA_ALL=1 FQA_OUT=$W/fq python3 /workspace/lillith/scratch-fringeqa/fringeqa.py thpolish $c assets/generated/$c | tail -1 > $W/fq_${tag}_$c.json; done
python3 tools/video-pipeline/qa_all.py --white-edge --mp4 $(for c in $C; do echo assets/generated/$c; done) > $W/we_$tag.txt 2>&1
cp $W/drop_scan.json $W/drop_scan_$tag.json 2>/dev/null || true
python3 $W/cut.py assets/generated $C > $W/cut_$tag.txt
echo DONE > $W/base_$tag.done
