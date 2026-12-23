cd /workspace/lillith/wt-b43
source ../qa43/env.sh
$C run --locked -j 2 -q -p import-manifest -- --input assets/generated/manifest.json --tag canonical
echo IMPORT $?
$C run --locked -j 2 -q -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
echo CHECK $?
