#!/bin/bash
# run-bg.sh NAME CMD... : run in its own session (pgid recorded for the watchdog), log to logs/NAME.log
P=/workspace/lillith/pkg-tc-b71; n=$1; shift
setsid bash -c 'echo $$ > '"$P/logs/$n.pgid"'; exec "$@"' _ "$@" > $P/logs/$n.log 2>&1 < /dev/null &
echo "started $n pid $!"
