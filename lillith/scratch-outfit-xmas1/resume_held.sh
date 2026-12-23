#!/bin/bash
S=/workspace/lillith/scratch-outfit-xmas1
cd "$S"
log() { echo "$(date +%H:%M) $*" >> STATUS.txt; }

# Keep the 8G floor
if ! pgrep -f "/workspace/lillith/scratch-outfit-xmas1/watchdisk.sh" >/dev/null; then
  nohup "$S/watchdisk.sh" >> watchdisk.log 2>&1 &
  disown
  log "started watchdisk.sh pid $!"
fi

# Official STATUS resume steps
"$S/resume_now.sh" >> resume_now.log 2>&1
rc=$?
if [ -e STOPQ ]; then
  log "held cleanups skipped (STOPQ after resume_now rc=$rc)"
  exit 0
fi

# Allow commitq to retry after a re-clean
unpin() {
  local c=$1
  if [ -f post_ok_needed.txt ]; then
    grep -vx "$c" post_ok_needed.txt > post_ok_needed.txt.tmp || true
    mv post_ok_needed.txt.tmp post_ok_needed.txt
  fi
}

disk_ok() {
  local c=$1
  [ -e STOPQ ] && { log "STOPQ during held cleanup before $c"; return 1; }
  local free
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9)
  if [ "$free" -lt 8 ]; then
    touch STOPQ
    log "disk ${free}G: stop before held cleanup $c"
    return 1
  fi
  return 0
}

# Held base clips not already committed (walk_sassy is handled by resume_now.sh)
for c in xmas__stalk_prowl_right xmas__strut_right xmas__drag_held; do
  grep -qx "$c" committed.txt 2>/dev/null && continue
  disk_ok "$c" || exit 0
  unpin "$c"
  log "held cleanup post1b start $c"
  ./post1b.sh "$c"
  log "held cleanup post1b end $c rc=$?"
done

# Held new clips: same postnew recipe as newq.sh / 09:26 manual re-clean
postnew_one() {
  local c=$1 sev=$2 notes=$3
  grep -qx "$c" committed.txt 2>/dev/null && return 0
  disk_ok "$c" || return 1
  log "held cleanup postnew start $c"
  ./postnew.sh "$c" "$sev" "$notes"
  log "held cleanup postnew end $c rc=$?"
  return 0
}

postnew_one xmas_oops_tie_slip_gasp 3 "Xmas close-call: bikini tie loosens, she catches it in time, gasps, bedroom gaze and a wink, reties it slowly. Fully covered every frame; face/upper-body push-in only." || exit 0
postnew_one xmas_oops_lean_top_shift_catch 3 "Xmas close-call: hands behind her neck, slight teasing tilt, top shifts and she settles it in time with a coy smile. Fully covered every frame; face/upper-body push-in only." || exit 0
postnew_one xmas_hair_twirl_tease 2 "Xmas idle variant: twirls a pigtail, lip bite, half-lidded bedroom gaze. Covered; face push-in." || exit 0
postnew_one xmas_hip_sway_slow 2 "Xmas idle variant: slow hip sway with a look over her shoulder. Covered; face push-in." || exit 0
postnew_one xmas_mistletoe_candycane_lean 2 "Xmas idle variant: leans on a candy cane under mistletoe and winks. Covered; face push-in." || exit 0

log "held cleanups finished"
