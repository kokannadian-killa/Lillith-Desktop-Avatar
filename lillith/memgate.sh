#!/bin/bash
# wait until >=2.5 GB available, then run the command
while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 2560 ]; do sleep 5; done
exec "$@"
