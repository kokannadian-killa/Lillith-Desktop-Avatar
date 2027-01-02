#!/usr/bin/env bash
# Install the maintenance helpers where Settings and the updater look for them.
#   install-maintenance.sh system [DESTDIR]
#   install-maintenance.sh user BIN_DIR DATA_DIR
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
case "${1:-}" in
  system)
    dest="${2:-}"
    install -d "$dest/opt/lillith/launch" "$dest/opt/lillith/bin" "$dest/usr/bin"
    for f in lillith-lean.sh lillith-shadows.sh lillith-update; do
      install -m755 "$HERE/$f" "$dest/opt/lillith/launch/$f"
    done
    ln -sfn /opt/lillith/launch/lillith-lean.sh "$dest/opt/lillith/bin/lillith-lean"
    ln -sfn /opt/lillith/launch/lillith-update "$dest/opt/lillith/bin/lillith-update"
    ln -sfn /opt/lillith/launch/lillith-lean.sh "$dest/usr/bin/lillith-lean"
    ln -sfn /opt/lillith/launch/lillith-update "$dest/usr/bin/lillith-update"
    ;;
  user)
    bin="${2:?user needs BIN_DIR}"; data="${3:?user needs DATA_DIR}"
    install -d "$bin" "$data/launch"
    bin="$(cd "$bin" && pwd)"; data="$(cd "$data" && pwd -P)"
    for f in lillith-lean.sh lillith-shadows.sh lillith-update; do
      install -m755 "$HERE/$f" "$data/launch/$f"
    done
    ln -sfn "$data/launch/lillith-lean.sh" "$bin/lillith-lean"
    ln -sfn "$data/launch/lillith-update" "$bin/lillith-update"
    ln -sfn "$data/launch/lillith-shadows.sh" "$bin/lillith-shadows.sh"
    ;;
  *) echo "usage: install-maintenance.sh system [DESTDIR] | user BIN_DIR DATA_DIR" >&2; exit 2 ;;
esac
