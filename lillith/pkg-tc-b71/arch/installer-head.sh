#!/usr/bin/env bash
# ┌────────────────────────────────────────────────────────────────────┐
# │  Lillith all-in-one installer for Arch / Garuda (KDE Plasma 6)      │
# │      bash Lillith-Install.sh            (works from fish)           │
# │  or  chmod +x Lillith-Install.sh && ./Lillith-Install.sh            │
# │  Options: -y/--yes   --gguf FILE   --no-voice   --keep-download     │
# │           --fetch-only (just download + check the pieces)           │
# │  Remove later:  lillith-uninstall   (or: sudo pacman -R lillith-bin) │
# └────────────────────────────────────────────────────────────────────┘
# This small script downloads the lillith-bin pacman package from the same GitHub
# release in ~50 MB pieces (Lillith-Install.p001 ...). Each piece resumes where it
# stopped, is retried until it arrives (Ctrl-C to give up; run again to continue),
# and is checked against the SHA-256 written below. Finished pieces are kept in
# ~/.cache/lillith-install/<build>/ and pieces already in ~/Downloads count too.
# No model (.gguf) is included or ever downloaded; Lillith talks to llama-server
# on 127.0.0.1:8080 only.
set -euo pipefail
REPO="@@REPO@@"; TAG="@@TAG@@"; BUILD="@@SHA@@"; PKG="@@PKG@@"; PKG_SHA256="@@PKG_SHA256@@"; PKG_SIZE=@@PKG_SIZE@@
PIECES=(
@@PIECES@@
)   # name:size:sha256, joined in this order
DEPS=(ffmpeg python python-numpy python-scipy python-opencv python-pillow)
API="${LILLITH_GH_API:-https://api.github.com}"
read -r -a SUDO <<<"${LILLITH_SUDO:-sudo}"   # the AppImage sets "sudo -A" (graphical password) or "pkexec"
MAX_TRIES="${LILLITH_TRIES:-0}"     # per piece; 0 = keep trying until it arrives (Ctrl-C stops)

YES=0 KEEP=0 FETCH_ONLY=0 FR_ARGS=()
while [[ $# -gt 0 ]]; do case "$1" in
  -y|--yes) YES=1; FR_ARGS+=(--yes) ;; --keep-download) KEEP=1 ;; --fetch-only) FETCH_ONLY=1; KEEP=1 ;;
  --no-voice) FR_ARGS+=(--no-voice) ;; --gguf) FR_ARGS+=(--gguf "${2:?--gguf needs a file}"); shift ;;
  --uninstall) exec /usr/bin/lillith-uninstall ;;
  -h|--help) sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;; esac; shift; done

B=$'\e[1m' G=$'\e[32m' Y=$'\e[33m' R=$'\e[31m' N=$'\e[0m'
step(){ printf '\n%s==> [%s/6] %s%s\n' "$B" "$1" "$2" "$N"; }
ok(){ printf '  %s✓%s %s\n' "$G" "$N" "$*"; }; warn(){ printf '  %s!%s %s\n' "$Y" "$N" "$*"; }
die(){ printf '\n%s✗ %s%s\n' "$R" "$*" "$N" >&2; exit 1; }
have(){ command -v "$1" >/dev/null 2>&1; }
human(){ numfmt --to=iec --suffix=B "$1" 2>/dev/null || echo "$1 bytes"; }
mb(){ echo $(( $1 / 1048576 )); }

[[ $EUID -ne 0 ]] || die "Run this as your normal user (not root / sudo). It asks for your password when pacman needs it."
[[ $FETCH_ONLY == 1 ]] || have pacman || die "This installer is for Arch-based systems (pacman not found)."
have curl || die "curl is needed (sudo pacman -S curl)."
SELF="$(readlink -f "${BASH_SOURCE[0]}")"; HERE="$(dirname "$SELF")"
WORK="${XDG_CACHE_HOME:-$HOME/.cache}/lillith-install/$BUILD"; mkdir -p "$WORK"
NP=${#PIECES[@]}

cat <<MSG
${B}Lillith all-in-one installer${N}  ($TAG, package $PKG, $(human $PKG_SIZE) in $NP pieces)
  1. download the pieces (resumable, retried, SHA-256 checked) and join them
  2. sudo pacman -S --needed: ${DEPS[*]} (+ python-onnxruntime)
  3. sudo pacman -U the package -> /opt/lillith (+ /usr/bin/lillith, app menu entry, icon)
  4-6. for you: old copies moved aside, her offline voice, your local model, a desktop shortcut, the KWin bridge
  Download cache: $WORK  (needs ~$(human $((PKG_SIZE*2))) free while installing, ~5 GB in /opt)
MSG
if [[ $YES == 0 && $FETCH_ONLY == 0 && -t 0 ]]; then read -r -p "Continue? [Y/n] " a || a=n; [[ -z $a || ${a,,} == y* ]] || exit 0; fi
avail=$(df --output=avail -B1 "$WORK" | tail -1)
(( avail > PKG_SIZE * 2 + 500000000 )) || die "Not enough free space in $WORK ($(human $avail)); need ~$(human $((PKG_SIZE*2)))."

sha(){ sha256sum "$1" | cut -d' ' -f1; }
TOKEN="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
if [[ -z $TOKEN ]] && have gh; then TOKEN="$(gh auth token 2>/dev/null || true)"; fi
IDS="$WORK/asset-ids.tsv"     # name<TAB>id, resolved once through the API and cached

json_ids(){   # stdin: JSON list of assets -> "name<TAB>id" lines
  if have python3; then python3 -c 'import json,sys; [print(a["name"]+"\t"+str(a["id"])) for a in json.load(sys.stdin)]'
  elif have jq; then jq -r '.[] | "\(.name)\t\(.id)"'
  else tr -d '\n' | grep -o '"url": *"[^"]*/releases/assets/[0-9]*"[^}]*"name": *"[^"]*"' |
       sed 's#.*/releases/assets/\([0-9]*\)".*"name": *"\([^"]*\)"#\2\t\1#'; fi
}
api(){ curl -fsSL --retry 5 --retry-all-errors --connect-timeout 20 -H "Authorization: Bearer $TOKEN" -H "Accept: application/vnd.github+json" "$@"; }
resolve_ids(){
  [[ -n $TOKEN ]] || return 1
  local rid page=1 out
  rid=$(api "$API/repos/$REPO/releases/tags/$TAG" | { if have python3; then python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])'; else grep -o '"id": *[0-9]*' | head -1 | tr -dc 0-9; fi; }) || return 1
  [[ -n $rid ]] || return 1
  : > "$IDS.tmp"
  while :; do
    out=$(api "$API/repos/$REPO/releases/$rid/assets?per_page=100&page=$page") || return 1
    [[ $out == "[]" || -z $out ]] && break
    json_ids <<<"$out" >> "$IDS.tmp"; ((page++)); ((page < 20)) || break
  done
  [[ -s $IDS.tmp ]] && mv "$IDS.tmp" "$IDS"
}
asset_id(){ [[ -s $IDS ]] || resolve_ids || true; [[ -s $IDS ]] && awk -F'\t' -v n="$1" '$1==n {print $2; exit}' "$IDS"; }
no_auth_help(){
  cat >&2 <<HELP

${R}✗ Couldn't download $1 (GitHub said $2).${N}
  The GitHub repo $REPO is private, so its release files need you to be signed in.
  Pick ONE, then run this installer again (finished pieces are kept):
    a) sudo pacman -S --needed github-cli && gh auth login       (easiest)
    b) set GH_TOKEN to a read-only token for the repo
    c) In your browser, open https://github.com/$REPO/releases/tag/$TAG
       and download the Lillith-Install.pNNN files into ~/Downloads (keep the names).
HELP
  exit 1
}

valid(){ [[ -f $1 && $(stat -L -c %s "$1") == "$2" ]] && [[ $(sha "$1") == "$3" ]]; }
DONE_BYTES=0
if [[ -t 2 ]]; then CURLP=-#; else CURLP=-sS; fi    # progress bar only in a terminal (the AppImage logs to a file)
dl(){   # out curl-args... ; sets code (HTTP status, empty when 2xx) and rc (curl exit)
  local out=$1; shift
  rc=0; code=$(curl -fL -C - --connect-timeout 20 --speed-limit 10240 --speed-time 30 $CURLP -w '%{http_code}' -o "$out" "$@") || rc=$?
  [[ $code == 2* || $code == 000 ]] && code=""
  [[ $rc == 0 ]] && rc=""
  return 0
}
fetch_piece(){   # index name size sha -> $WORK/name (verified)
  local i=$1 name=$2 size=$3 want=$4 dst="$WORK/$2" tmp="$WORK/$2.part" try=0 wait code id url loc have_b
  local tag="piece $i/$NP ($name, $(mb $DONE_BYTES)/$(mb $PKG_SIZE) MB done)"
  if [[ -f $dst ]]; then
    if valid "$dst" "$size" "$want"; then ok "$tag: cached, checksum OK"; return 0; fi
    warn "$name: cached copy is damaged, fetching it again"; rm -f "$dst"
  fi
  for c in "$HERE/$name" "$PWD/$name" "$HOME/Downloads/$name"; do
    if valid "$c" "$size" "$want"; then ln -sf "$(readlink -f "$c")" "$dst"; ok "$tag: found $c, checksum OK"; return 0; fi
  done
  while :; do
    ((++try))
    if [[ -f $tmp ]]; then have_b=$(stat -c %s "$tmp"); ((have_b <= size)) || { rm -f "$tmp"; have_b=0; }; else have_b=0; fi
    if ((have_b < size)); then
      printf '  %s: try %d%s\n' "$tag" "$try" "$( ((have_b)) && echo ", resuming at $(mb $have_b) MB" )"
      code="" rc=""
      if [[ -n $TOKEN ]] && id=$(asset_id "$name") && [[ -n $id ]]; then
        url="$API/repos/$REPO/releases/assets/$id"
        if have aria2c && loc=$(curl -fsS -o /dev/null -w '%{redirect_url}' --connect-timeout 20 -H "Authorization: Bearer $TOKEN" -H "Accept: application/octet-stream" "$url") && [[ -n $loc ]]; then
          # aria2c gets the signed download URL only (never the token)
          aria2c -q -c --allow-overwrite=true --auto-file-renaming=false --max-tries=1 --lowest-speed-limit=10K \
            --connect-timeout=20 -d "$WORK" -o "$name.part" "$loc" || rc=$?
        else
          # curl -L drops the Authorization header when the redirect goes to another host
          dl "$tmp" -H "Authorization: Bearer $TOKEN" -H "Accept: application/octet-stream" "$url"
          [[ $code == 401 ]] && die "GitHub refused the sign-in (401). Run 'gh auth login' again or set a valid GH_TOKEN, then run this again."
          [[ $code == 404 ]] && rm -f "$IDS"
        fi
      else
        [[ -n $TOKEN ]] && rm -f "$IDS"     # stale id list: resolve again next try
        dl "$tmp" "https://github.com/$REPO/releases/download/$TAG/$name"
        [[ -z $TOKEN && ( $code == 401 || $code == 403 || $code == 404 ) ]] && no_auth_help "$name" "$code"
      fi
      [[ $code == 416 || $rc == 33 ]] && rm -f "$tmp"     # server refused the resume point: start the piece over
    fi
    if [[ -f $tmp && $(stat -c %s "$tmp") == "$size" ]]; then
      if [[ $(sha "$tmp") == "$want" ]]; then mv -f "$tmp" "$dst"; ok "$tag: checksum OK"; return 0; fi
      warn "$name: checksum mismatch, downloading it again"; rm -f "$tmp"
    fi
    if [[ $MAX_TRIES != 0 ]] && ((try >= MAX_TRIES)); then
      die "$name still failed after $try tries. Run the installer again later; it continues where it stopped."
    fi
    wait=$(( try < 6 ? 2 ** try : 60 ))
    warn "$name: download interrupted${code:+ (HTTP $code)}${rc:+, curl $rc}; retrying in ${wait}s (Ctrl-C to stop; run again to continue)"
    sleep "$wait"
  done
}

step 1 "Downloading the package ($NP pieces of ~50 MB)"
[[ -n $TOKEN ]] && ok "GitHub sign-in: $( [[ -n ${GH_TOKEN:-${GITHUB_TOKEN:-}} ]] && echo GH_TOKEN || echo 'gh auth token')" ||
  warn "not signed in to GitHub (no gh login, no GH_TOKEN): only pieces already in ~/Downloads will work"
i=0
for p in "${PIECES[@]}"; do IFS=: read -r n s h <<<"$p"; ((++i)); fetch_piece "$i" "$n" "$s" "$h"; DONE_BYTES=$((DONE_BYTES + s)); done
ok "all $NP pieces: $(mb $DONE_BYTES) MB, every checksum OK"
if [[ $FETCH_ONLY == 1 ]]; then ok "--fetch-only: pieces are in $WORK; run the installer again without it to install"; exit 0; fi
echo "  joining ..."
for p in "${PIECES[@]}"; do cat "$WORK/${p%%:*}"; done > "$WORK/$PKG"
[[ $(sha "$WORK/$PKG") == "$PKG_SHA256" ]] || { rm -f "$WORK/$PKG"; die "Joined package checksum mismatch; run the installer again."; }
ok "$PKG: $(human $PKG_SIZE), SHA-256 OK"
# the pieces stay in $WORK until pacman -U succeeds, so a failed install never re-downloads

step 2 "System packages (sudo pacman -S --needed)"
want=("${DEPS[@]}")
pacman -T python-onnxruntime >/dev/null 2>&1 || want+=(python-onnxruntime-cpu)
missing=($(pacman -T "${want[@]}" || true))
if ((${#missing[@]})); then
  echo "  installing: ${missing[*]}"
  "${SUDO[@]}" pacman -S --needed --noconfirm "${missing[@]}" || die "pacman couldn't install: ${missing[*]}. Run 'sudo pacman -Syu' first, then this installer again."
fi
ok "dependencies present: ${want[*]}"
if pacman -Si llama.cpp >/dev/null 2>&1; then ok "llama.cpp is in your repos too (optional); Lillith uses her bundled llama-server b11829"; else ok "llama-server: bundled (llama.cpp b11829, loopback only)"; fi

step 3 "Installing the package (sudo pacman -U)"
pgrep -x lillith >/dev/null && { warn "Lillith is running; stopping her for the upgrade"; pkill -x lillith || true; sleep 1; }
"${SUDO[@]}" pacman -U --needed --noconfirm "$WORK/$PKG" || die "pacman -U failed (see above). The package stays in $WORK."
ok "installed: $(pacman -Q lillith-bin)  ->  /opt/lillith, /usr/bin/lillith"
[[ $KEEP == 1 ]] || { rm -f "$WORK/$PKG"; rm -f "$WORK"/*.p[0-9][0-9][0-9]; }

step 4 "Per-user setup: old copies, voice, model, desktop shortcut, Plasma (lillith-firstrun)"
# An old `cargo install` / zip install (~/.cargo/bin, ~/.local/bin, ...) would run instead
# of /usr/bin/lillith: move each aside to <name>.old-<date> (never deleted).
if [[ -r /opt/lillith/launch/lillith-shadows.sh ]]; then
  # shellcheck source=/dev/null
  . /opt/lillith/launch/lillith-shadows.sh && lillith_move_shadows
fi
hash -r
/usr/bin/lillith-firstrun "${FR_ARGS[@]}" || warn "lillith-firstrun reported a problem (see above); re-run it any time: /usr/bin/lillith-firstrun"

step 5 "Check"
/usr/bin/lillith --version && ok "$(grep -cE '^\[clips\.[^].]+\]$' /opt/lillith/assets/generated/manifest.toml) clips installed"
if r=$(python3 /opt/lillith/tools/video-pipeline/matte_model.py 2>&1); then ok "Pose Builder AI cut-out: $r"
else warn "Pose Builder AI cut-out isn't ready (it falls back to the plain-backdrop cut-out):"; printf '%s\n' "$r" | sed 's/^/    /'; fi
step 6 "Done"
cat <<MSG
  Start:      the Lillith icon on your desktop, app menu > Lillith, or:  /usr/bin/lillith   Settings: lillith-settings
  Your model: lillith setup --gguf /path/to/model.gguf  (loopback 127.0.0.1:8080 only)
  Uninstall:  lillith-uninstall     (or: sudo pacman -R lillith-bin)
  Guide:      /usr/share/doc/lillith-bin/INSTALL-arch.md
MSG
exit 0
