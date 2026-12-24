#!/usr/bin/env bash
# JVM unit tests for Android device access (files in picked folders, apps, Termux): off by default,
# approval binding and single use, stop all, audit fail-closed, path escapes. No device, no network.
set -euo pipefail
cd "$(dirname "$0")"
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  app/src/com/kokannadian/lillith/swarm/SwarmAudit.java \
  app/src/com/kokannadian/lillith/swarm/SwarmApprovals.java \
  app/src/com/kokannadian/lillith/swarm/DeviceAccess.java \
  app/src/com/kokannadian/lillith/swarm/ActionProposals.java \
  app/src/com/kokannadian/lillith/swarm/ProposalDisplay.java \
  app/src/com/kokannadian/lillith/swarm/TermuxOutput.java \
  app/test/java/com/kokannadian/lillith/swarm/DeviceAccessTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.swarm.DeviceAccessTests
