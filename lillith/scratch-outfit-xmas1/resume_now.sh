#!/bin/bash
S=/workspace/lillith/scratch-outfit-xmas1
cd "$S"
log() { echo "$(date +%H:%M) $*" >> STATUS.txt; }

rm -f STOPQ

# Let commitq retry walk_sassy after the re-post (old WARN must not block a later PASS)
if [ -f post_ok_needed.txt ]; then
  grep -vx 'xmas__walk_sassy_right' post_ok_needed.txt > post_ok_needed.txt.tmp || true
  mv post_ok_needed.txt.tmp post_ok_needed.txt
fi

free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9)
log "RESUMED (disk ${free}G) by disk-free routine; post1b walk_saunter/sassy/skip then postq/runq2/commitq/ztq/newq; 8G floor kept"

for c in xmas__walk_saunter_right xmas__walk_sassy_right xmas__walk_skip_right; do
  if [ -f "hf_$c.txt" ] && grep -q "PASS" "hf_$c.txt" && [ -f "post_$c.txt" ] && grep -q "frames .* OK" "post_$c.txt"; then
    log "skip post1b $c (already completed)"
    continue
  fi
  if [ -e STOPQ ]; then
    log "STOPQ during post1b before $c; queues not started"
    exit 0
  fi
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9)
  if [ "$free" -lt 8 ]; then
    touch STOPQ
    log "disk ${free}G: stop before post1b $c"
    exit 3
  fi
  log "post1b start $c"
  ./post1b.sh "$c"
  log "post1b end $c rc=$?"
done

if [ -e STOPQ ]; then
  log "STOPQ after post1b; queues not started"
  exit 0
fi

startq() {
  local name=$1 script=$2
  if pgrep -f "$S/$script|[.]/$script" >/dev/null; then
    log "$script already running"
  else
    nohup "./$script" >> "$name.log" 2>&1 &
    log "started $script pid $!"
  fi
}
startq postq postq.sh
startq runq2 runq2.sh
startq commitq commitq.sh
startq ztq ztq.sh
startq newq newq.sh
log "queues up after post1b"
