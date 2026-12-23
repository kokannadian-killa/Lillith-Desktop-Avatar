#!/bin/bash
# @@KIND@@ pre-release @@TAG@@ for main @@FULL@@. FOR THE LEAD (release owner) TO RUN; prepared by lillithTaskCompletionBot, NOT run.
# Creates a DRAFT pre-release, uploads every asset in this dir (checked by size + GitHub's sha256 digest), then
# publishes it as a PRE-release. Never deletes or edits any other release. Re-runnable (resumes missing assets).
set -uo pipefail
cd "$(dirname "$0")"
R=kokannadian-killa/Lillith-Desktop-Avatar; T=@@TAG@@; FULL=@@FULL@@
sha256sum --quiet -c SHA256SUMS || { echo "local assets don't match SHA256SUMS"; exit 1; }
ASSETS=(@@ASSETS@@)
gh release view $T -R $R >/dev/null 2>&1 || gh release create $T -R $R --draft --prerelease --target $FULL \
  --title "@@TITLE@@" --notes-file notes.md || exit 1
digest(){ gh api repos/$R/releases --paginate -q '.[]|select(.tag_name=="'$T'")|.assets[]|select(.name=="'$1'")|select(.state=="uploaded")|"\(.size) \(.digest)"'; }
for f in "${ASSETS[@]}"; do
  want="$(stat -c %s $f) sha256:$(sha256sum $f | cut -d' ' -f1)"; got=
  for try in 1 2 3 4 5 6 7 8; do
    got=$(digest $f); [ "$got" = "$want" ] && break
    echo "$(date +%T) upload $f try $try (have: $got)"; gh release upload $T -R $R --clobber $f || sleep 15
  done
  [ "$got" = "$want" ] || { echo "PART_FAIL $f $got != $want"; exit 1; }
  echo "ok $f $got"
done
echo "ALL_UPLOADED $(date +%T)"
[ "${NO_PUBLISH:-}" = 1 ] && { echo "NO_PUBLISH=1: left as draft"; exit 0; }
gh release edit $T -R $R --draft=false --prerelease && echo "PUBLISHED (pre-release) $(date +%T): https://github.com/$R/releases/tag/$T"
