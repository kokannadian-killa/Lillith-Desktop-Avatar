#!/bin/bash
# pauses MY driver scripts (bash descendants of run.sh) when free<8G; workers finish their step, no new step starts.
R=$(cat runi.pid)
paused=0
desc(){ local p=$1; echo $p; for k in $(pgrep -P $p); do desc $k; done; }
while kill -0 $R 2>/dev/null && [ ! -f STOPGUARD ]; do
  f=$(df --output=avail -BG / | tail -1 | tr -dc 0-9)
  B=$(for p in $(desc $R); do case "$(ps -o comm= -p $p)" in bash|*.sh) true;; *) false;; esac && echo $p; done)
  if [ $f -lt 8 ] && [ $paused = 0 ]; then kill -STOP $B; paused=1; echo "$(date +%H:%M) DISK ${f}G <8G: paused runi.sh driver scripts ($B) cleanly at step boundary" >> STATUS.txt
  elif [ $f -ge 9 ] && [ $paused = 1 ]; then kill -CONT $B; paused=0; echo "$(date +%H:%M) disk ${f}G: resumed" >> STATUS.txt; fi
  sleep 20; done
[ $paused = 1 ] && kill -CONT $B
