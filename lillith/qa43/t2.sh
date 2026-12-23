cd /workspace/lillith/wt-qa43
source ../qa43/env.sh
$C update -p lillith-settings-gui --offline
git diff --stat
$C test -p lillith-settings-gui -p lillith-core -p lillith-overlay -p lillith-setup --locked -j 2 --no-fail-fast
echo EXIT $?
