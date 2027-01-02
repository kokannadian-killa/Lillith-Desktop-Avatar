#!/usr/bin/env bash
# lillith-lean.sh: keep Arch / Garuda Linux systems lean across large Lillith installs.
#
# Usage:
#   lillith-lean.sh [--dry-run] [--clean-now] [--lean|--no-lean] [-y|--yes] [--dl-dir DIR] [--keep-download]
#
# Default ON: asks once in a terminal (Enter = yes). --lean or --yes applies without asking; --no-lean skips.
# Every step is idempotent, runs only when the underlying tool exists on the system,
# logs what it did, and never fails the caller if a step cannot run.
#
# What it does:
#   1. pacman cache: install pacman-contrib if missing, configure weekly paccache.timer
#      with /etc/systemd/system/paccache.service.d/keep1.conf (paccache -rk1).
#   2. journald logs: cap at 200 MB via /etc/systemd/journald.conf.d/size.conf, vacuum, restart.
#   3. Snapper root snapshots: if snapper + root config exist, set NUMBER_LIMIT=3,
#      NUMBER_LIMIT_IMPORTANT=2, TIMELINE_CREATE=no.
#   4. Stale PATH shadows: move older ~/.cargo/bin/lillith (etc.) aside to <name>.old-<date>
#      via lillith-shadows.sh (never deletes).
#   5. Post-install / --clean-now cleanup: remove older installer pieces and lillith-bin
#      package leftovers in the download/cache dir and run paccache -rk1 lillith-bin.
#
# Env (tests): LILLITH_ETC (default /etc), LILLITH_SUDO (default "sudo"),
#              LILLITH_CACHE_ROOT (default ~/.cache/lillith-install),
#              LILLITH_DL_DIR (default ~/Downloads), LILLITH_CURRENT_BUILD.

set -uo pipefail

_lean_say()  { printf '  %s\n' "$*"; }
_lean_ok()   { printf '  ✓ %s\n' "$*"; }
_lean_warn() { printf '  ! %s\n' "$*"; }
_lean_have() { command -v "$1" >/dev/null 2>&1; }

_lean_sudo() {
  local -a s=()
  if [[ -n ${LILLITH_SUDO+x} ]]; then
    if [[ -n ${LILLITH_SUDO} ]]; then
      read -r -a s <<<"${LILLITH_SUDO}"
    fi
  elif [[ ${EUID:-$(id -u)} -ne 0 ]]; then
    if _lean_have sudo; then
      s=(sudo)
    fi
  fi
  if (( ${#s[@]} > 0 )); then
    "${s[@]}" "$@"
  else
    "$@"
  fi
}

_lean_write_conf() {
  local path="$1" content="$2" dry="$3"
  local dir; dir="$(dirname "$path")"
  if [[ -f "$path" ]] && [[ "$(cat "$path" 2>/dev/null || true)" == "$content" ]]; then
    _lean_ok "$path already configured"
    return 1
  fi
  if [[ "$dry" == 1 ]]; then
    _lean_say "would write $path"
    return 0
  fi
  if _lean_sudo mkdir -p "$dir" 2>/dev/null && printf '%s\n' "$content" | _lean_sudo tee "$path" >/dev/null 2>&1; then
    _lean_ok "wrote $path"
    return 0
  else
    _lean_warn "could not write $path (skipped)"
    return 2
  fi
}

lillith_lean_paccache() {
  local dry="${1:-0}" etc="${LILLITH_ETC:-/etc}"
  _lean_have pacman || { _lean_say "pacman not found; skipping paccache setup"; return 0; }
  if ! _lean_have paccache; then
    if [[ "$dry" == 1 ]]; then
      _lean_say "would install pacman-contrib for paccache"
    else
      if _lean_sudo pacman -S --needed --noconfirm pacman-contrib >/dev/null 2>&1; then
        _lean_ok "installed pacman-contrib"
      else
        _lean_warn "could not install pacman-contrib (skipped)"
        return 0
      fi
    fi
  fi
  _lean_have paccache || [[ "$dry" == 1 ]] || { _lean_warn "paccache unavailable (skipped)"; return 0; }
  local conf="$etc/systemd/system/paccache.service.d/keep1.conf"
  local body
  body=$(printf '[Service]\nExecStart=\nExecStart=/usr/bin/paccache -rk1')
  local changed=0
  _lean_write_conf "$conf" "$body" "$dry"
  local rc=$?
  [[ $rc == 0 ]] && changed=1
  if _lean_have systemctl; then
    if [[ "$dry" == 1 ]]; then
      _lean_say "would daemon-reload and enable --now paccache.timer"
    else
      if [[ $changed == 1 ]]; then
        _lean_sudo systemctl daemon-reload >/dev/null 2>&1 || _lean_warn "systemctl daemon-reload failed (skipped)"
      fi
      if _lean_sudo systemctl enable --now paccache.timer >/dev/null 2>&1; then
        _lean_ok "paccache.timer enabled (keeps 1 version)"
      else
        _lean_warn "could not enable paccache.timer (skipped)"
      fi
    fi
  fi
  return 0
}

lillith_lean_journald() {
  local dry="${1:-0}" etc="${LILLITH_ETC:-/etc}"
  _lean_have journalctl || { _lean_say "journalctl not found; skipping journald cap"; return 0; }
  local conf="$etc/systemd/journald.conf.d/size.conf"
  local body
  body=$(printf '[Journal]\nSystemMaxUse=200M')
  local changed=0
  _lean_write_conf "$conf" "$body" "$dry"
  local rc=$?
  [[ $rc == 0 ]] && changed=1
  if [[ "$dry" == 1 ]]; then
    _lean_say "would vacuum journald to 200M and restart systemd-journald"
    return 0
  fi
  if _lean_sudo journalctl --vacuum-size=200M >/dev/null 2>&1; then
    _lean_ok "journald vacuumed to 200M"
  else
    _lean_warn "journalctl --vacuum-size=200M skipped"
  fi
  if [[ $changed == 1 ]] && _lean_have systemctl; then
    _lean_sudo systemctl restart systemd-journald >/dev/null 2>&1       && _lean_ok "restarted systemd-journald"       || _lean_warn "could not restart systemd-journald (skipped)"
  fi
  return 0
}

lillith_lean_snapper() {
  local dry="${1:-0}" etc="${LILLITH_ETC:-/etc}"
  _lean_have snapper || { _lean_say "snapper not found; skipping snapshot limits"; return 0; }
  if [[ ! -f "$etc/snapper/configs/root" ]] && ! _lean_sudo snapper -c root get-config >/dev/null 2>&1; then
    _lean_say "snapper root config not present; skipping"
    return 0
  fi
  if [[ "$dry" == 1 ]]; then
    _lean_say "would run snapper -c root set-config NUMBER_LIMIT=3 NUMBER_LIMIT_IMPORTANT=2 TIMELINE_CREATE=no"
    return 0
  fi
  if _lean_sudo snapper -c root set-config NUMBER_LIMIT=3 NUMBER_LIMIT_IMPORTANT=2 TIMELINE_CREATE=no >/dev/null 2>&1; then
    _lean_ok "snapper root capped (NUMBER_LIMIT=3, IMPORTANT=2, TIMELINE_CREATE=no)"
  else
    _lean_warn "could not update snapper root config (skipped)"
  fi
  return 0
}

lillith_lean_shadows() {
  local dry="${1:-0}"
  local here; here="$(cd "$(dirname "$(readlink -f "$BASH_SOURCE")")" && pwd)"
  local shadows=""
  for cand in "$here/lillith-shadows.sh" "/opt/lillith/launch/lillith-shadows.sh"; do
    [[ -r "$cand" ]] && { shadows="$cand"; break; }
  done
  if [[ -z "$shadows" ]]; then
    _lean_warn "lillith-shadows.sh not found; skipping PATH shadow check"
    return 0
  fi
  # shellcheck source=/dev/null
  . "$shadows"
  if [[ "$dry" == 1 ]]; then
    lillith_move_shadows --dry-run
  else
    lillith_move_shadows
  fi
  return 0
}

lillith_lean_cleanup() {
  local dry="${1:-0}" dl_dir="${2:-${LILLITH_DL_DIR:-$HOME/Downloads}}" keep_dl="${3:-0}"
  local cache_root="${LILLITH_CACHE_ROOT:-${XDG_CACHE_HOME:-$HOME/.cache}/lillith-install}"
  local cur_build="${LILLITH_CURRENT_BUILD:-}"
  local removed=0

  if [[ "$keep_dl" != 1 ]]; then
    if [[ -d "$dl_dir" ]]; then
      shopt -s nullglob
      local f
      for f in         "$dl_dir"/lillith-bin-*.pkg.tar.zst         "$dl_dir"/lillith-bin-*.pkg.tar.zst.*         "$dl_dir"/Lillith-Install.p[0-9][0-9][0-9]         "$dl_dir"/Lillith-*.part.*         "$dl_dir"/lillith-*.part.*
      do
        [[ -e "$f" ]] || continue
        if [[ "$dry" == 1 ]]; then
          _lean_say "would remove $f"
        else
          rm -f -- "$f" 2>/dev/null && removed=$((removed + 1)) || true
        fi
      done
      shopt -u nullglob
    fi
    if [[ -d "$cache_root" && -z "$cur_build" ]]; then
      _lean_say "current build unknown; keeping all installer cache folders"
    elif [[ -d "$cache_root" ]]; then
      shopt -s nullglob
      local d base
      for d in "$cache_root"/*; do
        [[ -d "$d" ]] || continue
        base="$(basename "$d")"
        # Never remove resumable update downloads or the build just installed.
        [[ "$base" == update || "$base" == "$cur_build" ]] && continue
        if [[ ${#base} -ge 7 && ${#cur_build} -ge 7 && "$base" =~ ^[0-9a-fA-F]+$ && "$cur_build" =~ ^[0-9a-fA-F]+$ ]]; then
          [[ "${base,,}" == "${cur_build,,}"* || "${cur_build,,}" == "${base,,}"* ]] && continue
        fi
        if [[ "$dry" == 1 ]]; then
          _lean_say "would remove stale installer cache $d"
        else
          rm -rf -- "$d" 2>/dev/null && removed=$((removed + 1)) || true
        fi
      done
      shopt -u nullglob
    fi
    if [[ "$dry" == 0 ]]; then
      if (( removed > 0 )); then
        _lean_ok "removed $removed old installer piece(s)/cache item(s)"
      else
        _lean_ok "no leftover installer pieces found"
      fi
    fi
  else
    _lean_say "keeping downloaded installer pieces (--keep-download)"
  fi

  if _lean_have paccache; then
    if [[ "$dry" == 1 ]]; then
      _lean_say "would run paccache -rk1 lillith-bin"
    else
      if _lean_sudo paccache -rk1 lillith-bin >/dev/null 2>&1; then
        _lean_ok "trimmed pacman cache for lillith-bin (kept 1)"
      else
        _lean_warn "paccache -rk1 lillith-bin skipped"
      fi
    fi
  fi
  return 0
}

# True when [maintenance] keep_system_lean = false in the user's config.
lillith_lean_disabled_by_config() {
  local cf="${XDG_CONFIG_HOME:-$HOME/.config}/lillith/config.toml"
  [[ -f $cf && -r $cf ]] || return 1
  awk '
    { sub(/\r$/, "") }
    /^[[:space:]]*#/ { next }
    /^[[:space:]]*\[/ {
      h=$0; sub(/#.*/, "", h); gsub(/[[:space:]"\047]/, "", h); section=h; next
    }
    {
      s=$0; gsub(/[[:space:]"\047]/, "", s)
      if (section == "[maintenance]" && s ~ /^keep_system_lean=false(#.*)?$/) disabled=1
      if (section == "" && s ~ /^maintenance\.keep_system_lean=false(#.*)?$/) disabled=1
      if (section == "" && s ~ /^maintenance=\{.*keep_system_lean=false[,}]/) disabled=1
    }
    END { exit disabled ? 0 : 1 }
  ' "$cf"
}

_lean_confirm() {
  cat <<'MSG'
  Keep my system lean will:
    - install pacman-contrib if needed and run paccache -rk1 weekly (keeps 1 cached version)
    - cap system logs (journald) at 200 MB and trim existing logs
    - limit Snapper root snapshots (3 regular, 2 important; no timeline snapshots)
    - move older shadowing Lillith programs aside (renamed to .old-<date>, not deleted)
    - remove leftover installer downloads and old installer caches
  System settings may need your sudo password.
MSG
  local ans=""
  while true; do
    printf '  Apply these lean-system settings? [Y/n] '
    if ! IFS= read -r ans; then
      printf '\n'
      return 1
    fi
    case "${ans,,}" in
      ""|y|yes) return 0 ;;
      n|no) return 1 ;;
      *) _lean_say "Please answer y or n (Enter = yes)." ;;
    esac
  done
}

lillith_lean_apply() {
  local dry=0 clean_only=0 no_lean=0 force_lean=0 yes=0 consent_only=0 keep_dl=0 dl_dir="${LILLITH_DL_DIR:-$HOME/Downloads}"
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --no-lean) no_lean=1 ;;
      --lean) force_lean=1 ;;
      -y|--yes) yes=1 ;;
      --consent-only) consent_only=1 ;;
      --dry-run) dry=1 ;;
      --clean-now) clean_only=1 ;;
      --keep-download) keep_dl=1 ;;
      --dl-dir) dl_dir="${2:?--dl-dir needs a path}"; shift ;;
      --dl-dir=*) dl_dir="${1#*=}" ;;
      -h|--help)
        sed -n '2,23p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
        return 0
        ;;
      *) _lean_warn "unknown option: $1 (ignored)" ;;
    esac
    shift
  done

  if [[ "$no_lean" == 1 ]]; then
    _lean_say "lean-system setup skipped (--no-lean)"
    [[ $consent_only == 1 ]] && return 10
    return 0
  fi

  if [[ "$clean_only" == 1 ]]; then
    _lean_say "Running Lillith lean-system cleanup now..."
    lillith_lean_cleanup "$dry" "$dl_dir" "$keep_dl"
    lillith_lean_journald "$dry"
    lillith_lean_shadows "$dry"
    return 0
  fi

  if lillith_lean_disabled_by_config; then
    _lean_say "lean-system setup skipped ([maintenance] keep_system_lean = false in config.toml)"
    [[ $consent_only == 1 ]] && return 10
    return 0
  fi
  if [[ "$force_lean" == 0 && "$yes" == 0 && "$dry" == 0 && -t 0 ]]; then
    if ! _lean_confirm; then
      _lean_say "lean-system setup skipped"
      [[ $consent_only == 1 ]] && return 10
      return 0
    fi
  fi
  [[ $consent_only == 1 ]] && return 0

  _lean_say "Configuring lean system (pacman cache, 200M journald cap, snapper limits, PATH shadows, leftover cleanup; pass --no-lean to skip)..."
  lillith_lean_paccache "$dry"
  lillith_lean_journald "$dry"
  lillith_lean_snapper "$dry"
  lillith_lean_shadows "$dry"
  lillith_lean_cleanup "$dry" "$dl_dir" "$keep_dl"
  return 0
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  lillith_lean_apply "$@"
fi
