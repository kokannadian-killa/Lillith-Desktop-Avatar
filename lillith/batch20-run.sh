#!/bin/bash
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-batch20 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
L=/workspace/lillith
others(){ ps -eo pid,ppid,comm | awk -v me=$$ '{c[$1]=$3;p[$1]=$2;n[NR]=$1} END{k=0;for(i in n){x=n[i]; if((c[x]=="cargo"||c[x]=="cargo-clippy")&&c[p[x]]!="cargo"&&c[p[x]]!="cargo-clippy")k++} print k}'; }
waitload(){ while [ "$(others)" -gt 2 ]; do sleep 15; done; echo "load ok $(others) at $(date +%T)"; }
cd $L/wt-integrate
waitload
$L/gate-batch20.sh > $L/gate-batch9.log 2>&1; echo "GATE_RC $?" >> $L/gate-batch9.log
SMOKE_NO_BUILD=1 SMOKE_OUT=$L/target-batch20/smoke timeout 300 tools/smoke.sh > $L/smoke-batch9.log 2>&1; echo "SMOKE_EXIT $?" >> $L/smoke-batch9.log
for a in "-p lillith --no-default-features --features windows" "-p lillith-settings-gui" "-p lillith-admin"; do echo "=== $a"; /home/box/.cargo/bin/cargo +1.85 check --locked -j 2 --target x86_64-pc-windows-gnu $a 2>&1 | tail -3; echo "rc ${PIPESTATUS[0]}"; done > $L/batch9-win.log 2>&1
cargo +1.85 run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check > $L/import-batch9.log 2>&1; echo "IMPORT_EXIT $?" >> $L/import-batch9.log; git status --short >> $L/import-batch9.log
touch $L/batch9.done
