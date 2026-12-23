#!/bin/bash
set -e
cd /workspace/lillith/pkg-b76/arch
bash stage.sh
bash pack.sh
bash appimage.sh
bash finalize.sh
echo ARCH_ALL_DONE
