#!/bin/bash
S=/workspace/lillith/scratch-outfit-xmas1; cd $S
declare -A SEV=([xmas_oops_strap_catch_giggle]=3 [xmas_oops_tie_slip_gasp]=3 [xmas_oops_lean_top_shift_catch]=3 [xmas_hair_twirl_tease]=2 [xmas_hip_sway_slow]=2 [xmas_mistletoe_candycane_lean]=2)
declare -A NOTE=([xmas_oops_strap_catch_giggle]="Xmas close-call: bikini strap slides, she catches it in time with a slow seductive look, lip bite and giggle, fixes it slowly. Fully covered every frame; face/upper-body push-in only."
 [xmas_oops_tie_slip_gasp]="Xmas close-call: bikini tie loosens, she catches it in time, gasps, bedroom gaze and a wink, reties it slowly. Fully covered every frame; face/upper-body push-in only."
 [xmas_oops_lean_top_shift_catch]="Xmas close-call: hands behind her neck, slight teasing tilt, top shifts and she settles it in time with a coy smile. Fully covered every frame; face/upper-body push-in only."
 [xmas_hair_twirl_tease]="Xmas idle variant: twirls a pigtail, lip bite, half-lidded bedroom gaze. Covered; face push-in."
 [xmas_hip_sway_slow]="Xmas idle variant: slow hip sway with a look over her shoulder. Covered; face push-in."
 [xmas_mistletoe_candycane_lean]="Xmas idle variant: leans on a candy cane under mistletoe and winks. Covered; face push-in.")
while true; do
  [ -e STOPQ ] && exit 0
  for c in $(grep " zt rc=0" queue.log | awk '{print $1}'); do grep -q "^$c new done" queue.log && continue; ./postnew.sh $c ${SEV[$c]} "${NOTE[$c]}"; done
  n=$(grep -c " new done" queue.log); [ $n -ge 6 ] && exit 0; sleep 60
done
