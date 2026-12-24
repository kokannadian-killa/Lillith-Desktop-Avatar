#!/usr/bin/env python3
"""Fails if a compiled method calls itself before any branch or return, so it can never finish.

An anonymous class whose method has the same name as an outer one hides the outer one, and a bare
call then recurses forever. The compiler accepts that; build-apk.sh runs this after javac.

Usage: check-recursion.py <classes dir> [javap]
"""
import os, re, subprocess, sys

root, javap = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else "javap")
files = [os.path.join(d, f) for d, _, fs in os.walk(root) for f in fs if f.endswith(".class")]
if not files:
    sys.exit("check-recursion: no classes in " + root)
out = subprocess.run([javap, "-p", "-c", "-s", *files], check=True, capture_output=True, text=True).stdout
bad, methods, name, desc, live = [], 0, None, None, False
for line in out.splitlines():
    m = re.match(r"^  \S.*?([\w$<>]+)\(.*\).*;$", line)
    if m:
        name, live = m.group(1), False
        continue
    m = re.match(r"^    descriptor: (\S+)$", line)
    if m:
        desc = m.group(1)
        continue
    if line == "    Code:":
        live, methods = True, methods + 1
        continue
    m = re.match(r"^\s+\d+: (\w+)(.*)$", line)
    if not (m and live):
        continue
    op, rest = m.groups()
    if re.match(r"(if|goto|tableswitch|lookupswitch|athrow|\w*return$)", op):
        live = False
    elif op.startswith("invoke"):
        # javap leaves the class name out when a method calls one of its own class
        c = re.search(r"// (?:Interface)?Method (\S+)$", rest)
        if c and c.group(1) == f"{name}:{desc}":
            bad.append(f"{name}{desc}")
print(f"check-recursion: {methods} methods, {len(bad)} endless")
if bad:
    sys.exit("endless self-call in: " + ", ".join(bad))
