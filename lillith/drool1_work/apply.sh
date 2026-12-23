set -e
W=/workspace/lillith/drool1_work
C=thirsty_pant_drool_lean
cd /workspace/lillith/wt-polish-drool1
python3 $W/drop.py assets/generated $C --apply > $W/drop_apply.txt
python3 $W/protect_strand.py >> $W/drop_apply.txt
cd $W
python3 mfix.py $C > mfix_log.txt
python3 protect_strand.py >> mfix_log.txt
fr=$(python3 e2sel.py $C)
echo "edge2 frames: $fr" >> mfix_log.txt
[ -n "$fr" ] && python3 edge2.py $C $fr >> mfix_log.txt && python3 protect_strand.py >> mfix_log.txt
cd /workspace/lillith/wt-polish-drool1
python3 tools/video-pipeline/pack_mp4.py assets/generated/$C --force --manifest assets/generated/manifest.json > $W/pack1.txt 2>&1
echo DONE > $W/apply.done
