#!/usr/bin/env bash
# Joins Lillith-main-linux.zip.part1, .part2, ... (in this folder) back into
# Lillith-main-linux.zip and checks it against Lillith-main-linux.zip.sha256.
# Usage: bash join-and-verify.sh      (run it in the folder with the parts)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
Z=Lillith-main-linux.zip
[[ -f $Z.sha256 ]] || { echo "error: $Z.sha256 is missing; put every release file in this folder" >&2; exit 1; }
parts=()
for ((i = 1; ; i++)); do [[ -f $Z.part$i ]] || break; parts+=("$Z.part$i"); done
((${#parts[@]})) || { echo "error: no $Z.part1 here" >&2; exit 1; }
echo "joining ${#parts[@]} parts -> $Z"
cat -- "${parts[@]}" > "$Z.joining"
mv -f -- "$Z.joining" "$Z"
if sha256sum -c -- "$Z.sha256"; then
  echo "OK: $Z is complete. You can delete the .part files now."
else
  echo "error: checksum mismatch; download the parts again" >&2; exit 1
fi
