#!/bin/bash
S=/workspace/lillith/scratch-flirt
for c in $(awk '{print $1}' $S/jobs2.txt); do
  f=$S/post_$c.txt; [ -s $f ] || { echo "$c PENDING"; continue; }
  we=$(grep -oE '(OK|FAIL) +white-edge' $f | head -1 | awk '{print $1}'); fq=$(grep -oE "fringeqa $c [A-Z]+" $f | awk '{print $3}')
  pc=$(grep -oE 'normal-framing [0-9.]+px|specks \(>3px from body, a>16\) [0-9]+|loop seam [0-9.]+px' $f | tr '\n' ' ')
  echo "$c we=$we fqa=$fq $pc"
done
