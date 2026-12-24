#!/usr/bin/env bash
# JVM unit tests for the Android swarm core (planning parse and fallback, path escapes, approval
# binding and single use, denial / leaving / timeout, stop mid-task, audit fail-closed, restart state).
# No device, no Gradle, no network, no android.jar.
#
#   JAVA_HOME=... android/swarm-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
JAVA_HOME=${JAVA_HOME:-}
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/cls"
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  app/src/com/kokannadian/lillith/swarm/SwarmPaths.java \
  app/src/com/kokannadian/lillith/swarm/SwarmPlan.java \
  app/src/com/kokannadian/lillith/swarm/SwarmOps.java \
  app/src/com/kokannadian/lillith/swarm/ActionProposals.java \
  app/src/com/kokannadian/lillith/swarm/ProposalDisplay.java \
  app/src/com/kokannadian/lillith/swarm/SwarmAudit.java \
  app/src/com/kokannadian/lillith/swarm/SwarmApprovals.java \
  app/src/com/kokannadian/lillith/swarm/SwarmEngine.java \
  app/src/com/kokannadian/lillith/swarm/SwarmTemplates.java \
  app/test/java/com/kokannadian/lillith/swarm/SwarmTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.swarm.SwarmTests
