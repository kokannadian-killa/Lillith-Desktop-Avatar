#!/usr/bin/env bash
# Tests for the lillith-bin per-user helpers (lillith-shadows.sh) and the package's
# desktop entry. No root, no network: everything runs in a temp HOME.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; ROOT="$(cd "$HERE/../.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
fail(){ echo "FAIL: $*" >&2; exit 1; }
pass=0; ok(){ pass=$((pass + 1)); echo "ok - $*"; }

# A fake system: /usr/bin -> /opt/lillith/launch links, like the package.
SYS="$T/usr/bin"; OPT="$T/opt/lillith"; mkdir -p "$SYS" "$OPT/launch" "$OPT/bin"
for n in lillith lillith-settings lillith-setup-wizard lillith-uninstall; do
  printf '#!/bin/sh\necho packaged-%s\n' "$n" > "$OPT/launch/$n"; chmod +x "$OPT/launch/$n"; ln -s "$OPT/launch/$n" "$SYS/$n"
done
export HOME="$T/home" LILLITH_SYSBIN="$SYS" LILLITH_OPT="$OPT"; unset CARGO_HOME XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME LILLITH_CURRENT_BUILD LILLITH_KEEP_BIN_DIR
mkdir -p "$HOME/.cargo/bin" "$HOME/.local/bin" "$T/earlier" "$T/later"
mk(){ printf '#!/bin/sh\necho stale\n' > "$1"; chmod +x "$1"; }
mk "$HOME/.cargo/bin/lillith"; mk "$HOME/.cargo/bin/lillith-settings"
mk "$HOME/.local/bin/lillith-setup-wizard"; mk "$T/earlier/lillith-uninstall"
mk "$T/later/lillith"                                   # after /usr/bin: not a shadow
ln -s "$SYS/lillith-settings" "$HOME/.local/bin/lillith-settings"   # points at the package: keep
mk "$HOME/.local/bin/lillith-say"                       # not one of ours: keep
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$T/earlier:$SYS:$T/later:/usr/bin:/bin"

. "$HERE/lillith-shadows.sh"
[[ $(type -P lillith) == "$HOME/.cargo/bin/lillith" ]] || fail "setup: cargo lillith should shadow"
dirs="$(lillith_shadow_dirs)"
grep -qx "$T/earlier" <<<"$dirs" || fail "PATH dir before /usr/bin not checked: $dirs"
! grep -qx "$T/later" <<<"$dirs" || fail "PATH dir after /usr/bin checked"
ok "shadow dirs: ~/.cargo/bin, ~/.local/bin and PATH dirs before /usr/bin only"

dry="$(lillith_move_shadows --dry-run)"
[[ -e $HOME/.cargo/bin/lillith ]] || fail "--dry-run moved something"
grep -q "would move $HOME/.cargo/bin/lillith ->" <<<"$dry" || fail "dry run: $dry"
ok "--dry-run only prints"

out="$(lillith_move_shadows)"; echo "$out"
for f in "$HOME/.cargo/bin/lillith" "$HOME/.cargo/bin/lillith-settings" "$HOME/.local/bin/lillith-setup-wizard" "$T/earlier/lillith-uninstall"; do
  [[ ! -e $f ]] || fail "$f not moved"
  m=( "$f".old-* ); [[ -f ${m[0]} ]] || fail "$f: no $f.old-<date>"
  [[ $(cat "${m[0]}") == *stale* ]] || fail "moved copy changed"
  grep -q "moved $f -> $f.old-" <<<"$out" || fail "move of $f not printed"
done
[[ -L $HOME/.local/bin/lillith-settings ]] || fail "link to the package moved"
[[ -f $HOME/.local/bin/lillith-say && -f $T/later/lillith ]] || fail "unrelated files moved"
hash -r; [[ $(type -P lillith) == "$SYS/lillith" ]] || fail "lillith still resolves to $(type -P lillith)"
ok "stale programs moved to <name>.old-<date> (none deleted); /usr/bin/lillith wins"

out2="$(lillith_move_shadows)"; grep -q "no stale lillith programs" <<<"$out2" || fail "second run: $out2"
mk "$HOME/.cargo/bin/lillith"; lillith_move_shadows >/dev/null
[[ $(ls "$HOME/.cargo/bin" | grep -c '^lillith\.old-') -ge 2 ]] || fail "a second move overwrote the first backup"
ok "idempotent; a later shadow gets its own backup name"

# desktop entry: absolute Exec, Icon=lillith
D="$ROOT/linux/lillith.desktop"
grep -qx 'Exec=/usr/bin/lillith' "$D" || fail "$D: Exec must be /usr/bin/lillith"
grep -qx 'Exec=/usr/bin/lillith-settings' "$D" || fail "$D: settings Exec must be absolute"
grep -qx 'Icon=lillith' "$D" || fail "$D: Icon=lillith"
! grep -E '^Exec=[^/]' "$D" || fail "$D: relative Exec"
ok "lillith.desktop: absolute Exec, Icon=lillith"

# desktop shortcut: xdg-user-dir DESKTOP, chmod +x, gio metadata::trusted
mkdir -p "$T/stub" "$HOME/Schreibtisch"
printf '#!/bin/sh\n[ "$1" = DESKTOP ] && echo "%s/Schreibtisch"\n' "$HOME" > "$T/stub/xdg-user-dir"
printf '#!/bin/sh\necho "$*" >> "%s/gio.log"\n' "$T" > "$T/stub/gio"; chmod +x "$T/stub/"*
PATH="$T/stub:$PATH" lillith_desktop_shortcut "$D" >/dev/null
f="$HOME/Schreibtisch/lillith.desktop"
[[ -x $f ]] || fail "desktop shortcut not executable"; cmp -s "$f" "$D" || fail "shortcut differs"
grep -q -- "set -- $f metadata::trusted true" "$T/gio.log" || fail "gio not called: $(cat "$T/gio.log" 2>/dev/null)"
rm "$T/stub/xdg-user-dir" "$T/stub/gio"
PATH="$T/stub:/usr/bin:/bin" HOME="$T/h2" lillith_desktop_shortcut "$D" >/dev/null
[[ -x $T/h2/Desktop/lillith.desktop ]] || fail "no xdg-user-dir: ~/Desktop fallback"
ok "desktop shortcut: xdg desktop dir, +x, gio trusted; ~/Desktop fallback"

# firstrun / wrapper parse and use absolute paths
bash -n "$HERE/lillith-firstrun" "$HERE/lillith-uninstall" && sh -n "$HERE/lillith-wrapper"
grep -q '"$SYSBIN/lillith" setup --auto-gguf' "$HERE/lillith-firstrun" || fail "firstrun: auto-gguf"
grep -q -- '--systemd' "$HERE/lillith-firstrun" || fail "firstrun: voice --systemd"
grep -q 'systemctl --user enable --now lillith-voice.service' "$HERE/lillith-firstrun" || fail "firstrun: enable voice"
ok "firstrun: shadows, --systemd + enable --now lillith-voice, setup --auto-gguf"
# install.sh's model list: same order as `lillith setup --auto-gguf`
eval "$(sed -n '/^ram_bytes() {/,/^find_llama() {/p' "$ROOT/linux/install.sh" | sed '$d')"
M="$T/models"; mkdir -p "$M" "$HOME/AI/models"; G=$((1024 ** 3))
mkg(){ truncate -s "$2" "$1"; }
mkg "$M/mistral-7b-instruct-q4_k_m.gguf" $((4 * G + G / 14)); mkg "$M/llama-2-13b-q4_k_m.gguf" $((7 * G + 4 * G / 10)); mkg "$M/phi-3-mini-q4.gguf" $((2 * G + G / 4))
mkg "$M/dolphin-2.9-llama3-8b-q4_k_m.gguf" $((4 * G + 9 * G / 10)); mkg "$M/dolphin-3b-q8.gguf" $((3 * G + G / 2))
mkg "$M/qwen2-0.5b.gguf" $((G / 2))
ko=$(( 76 * G / 10 ))   # Ko's laptop: 7.6 GiB (firstrun used to take mistral-7b, the first glob match)
first=$(printf '%s\n' "$M"/*.gguf | LILLITH_RAM_BYTES=$ko gguf_rank | head -1)
[[ $first == "$M/dolphin-3b-q8.gguf" ]] || fail "7.6 GB: want the Dolphin that fits, got $first"
order=$(printf '%s\n' "$M"/*.gguf | LILLITH_RAM_BYTES=$ko gguf_rank | xargs -n1 basename | tr '\n' ' ')
[[ $order == "dolphin-3b-q8.gguf qwen2-0.5b.gguf phi-3-mini-q4.gguf mistral-7b-instruct-q4_k_m.gguf dolphin-2.9-llama3-8b-q4_k_m.gguf llama-2-13b-q4_k_m.gguf " ]] || fail "order: $order"
LILLITH_RAM_BYTES=$ko gguf_too_big "$M/llama-2-13b-q4_k_m.gguf" || fail "a 13B should be too big for 7.6 GB"
! LILLITH_RAM_BYTES=$ko gguf_too_big "$M/phi-3-mini-q4.gguf" || fail "phi-3 fits"
P="$HOME/AI/models/dolphin3.0-llama3.2-3b-q4_k_m.gguf"; mkg "$P" $((2 * G))
first=$(printf '%s\n' "$M"/*.gguf "$P" | LILLITH_RAM_BYTES=$ko gguf_rank | head -1)
[[ $first == "$P" ]] || fail "the preferred file must win, got $first"
ok "install.sh model list: preferred, Dolphin that fits, smallest that fits; too big is flagged"
# the AI cut-out model: one folder (U2NET_HOME) for every tool, checked by firstrun
grep -q 'U2NET_HOME=/opt/lillith/models/rembg; export U2NET_HOME' "$HERE/lillith-wrapper" || fail "wrapper: U2NET_HOME"
grep -q 'tools/video-pipeline/matte_model.py' "$HERE/lillith-firstrun" && grep -q -- '--verify' "$HERE/lillith-firstrun" || fail "firstrun: matte model check"
W="$T/wrap"; mkdir -p "$W/opt/lillith/bin"; printf '#!/bin/sh\necho "U2=$U2NET_HOME"\n' > "$W/opt/lillith/bin/lillith"; chmod +x "$W/opt/lillith/bin/lillith"
sed "s#/opt/lillith#$W/opt/lillith#g" "$HERE/lillith-wrapper" > "$W/lillith"; chmod +x "$W/lillith"
[[ $(env -u U2NET_HOME "$W/lillith") == "U2=" ]] || fail "wrapper set U2NET_HOME without a model"
mkdir -p "$W/opt/lillith/models/rembg"; : > "$W/opt/lillith/models/rembg/isnet-anime.onnx"
[[ $(env -u U2NET_HOME "$W/lillith") == "U2=$W/opt/lillith/models/rembg" ]] || fail "wrapper: U2NET_HOME not the bundled folder"
[[ $(U2NET_HOME=/mine "$W/lillith") == "U2=/mine" ]] || fail "wrapper overrode the user's U2NET_HOME"
ok "wrapper: U2NET_HOME = the bundled models/rembg (yours wins); firstrun verifies the model"
echo "# $pass passed"


# ── lillith-lean.sh tests (fake tools + fake /etc, no root) ─────────
FAKEBIN="$T/fakebin"; FAKEETC="$T/fakeetc"; FAKEDL="$T/fakedl"; FAKECACHE="$T/fakecache"; LOG="$T/lean.log"
mkdir -p "$FAKEBIN" "$FAKEETC/snapper/configs" "$FAKEDL" "$FAKECACHE/oldsha" "$FAKECACHE/cursha"
touch "$FAKEETC/snapper/configs/root"
touch "$FAKEDL/lillith-bin-0.0.1.old-1-x86_64.pkg.tar.zst" "$FAKEDL/Lillith-Install.p001" "$FAKEDL/keep-me.txt"
: > "$LOG"
for tool in pacman paccache systemctl journalctl snapper; do
  printf '#!/bin/sh\necho "%s $*" >> "%s"\nexit 0\n' "$tool" "$LOG" > "$FAKEBIN/$tool"
  chmod +x "$FAKEBIN/$tool"
done

# --no-lean skips everything
out="$(LILLITH_ETC="$FAKEETC" LILLITH_SUDO="" LILLITH_DL_DIR="$FAKEDL" LILLITH_CACHE_ROOT="$FAKECACHE" LILLITH_CURRENT_BUILD=cursha PATH="$FAKEBIN:$PATH" bash "$HERE/lillith-lean.sh" --no-lean)"
[[ -e "$FAKEDL/Lillith-Install.p001" ]] || fail "--no-lean should not remove files"
[[ ! -s "$LOG" ]] || fail "--no-lean should not invoke system tools"
ok "lillith-lean.sh --no-lean skips all actions"

# Full run configures paccache, journald, snapper, cleans old pieces & cache, keeps current build + unrelated files
out="$(LILLITH_ETC="$FAKEETC" LILLITH_SUDO="" LILLITH_DL_DIR="$FAKEDL" LILLITH_CACHE_ROOT="$FAKECACHE" LILLITH_CURRENT_BUILD=cursha PATH="$FAKEBIN:$PATH" bash "$HERE/lillith-lean.sh")"
grep -qx 'ExecStart=/usr/bin/paccache -rk1' "$FAKEETC/systemd/system/paccache.service.d/keep1.conf" || fail "keep1.conf missing"
grep -qx 'SystemMaxUse=200M' "$FAKEETC/systemd/journald.conf.d/size.conf" || fail "size.conf missing"
grep -q 'systemctl enable --now paccache.timer' "$LOG" || fail "paccache.timer not enabled"
grep -q 'journalctl --vacuum-size=200M' "$LOG" || fail "journalctl vacuum not run"
grep -q 'snapper -c root set-config NUMBER_LIMIT=3 NUMBER_LIMIT_IMPORTANT=2 TIMELINE_CREATE=no' "$LOG" || fail "snapper not configured"
grep -q 'paccache -rk1 lillith-bin' "$LOG" || fail "paccache -rk1 lillith-bin not run"
[[ ! -e "$FAKEDL/Lillith-Install.p001" && ! -e "$FAKEDL/lillith-bin-0.0.1.old-1-x86_64.pkg.tar.zst" ]] || fail "old pieces not cleaned"
[[ -e "$FAKEDL/keep-me.txt" ]] || fail "unrelated file deleted"
[[ ! -d "$FAKECACHE/oldsha" && -d "$FAKECACHE/cursha" ]] || fail "cache cleanup wrong"
ok "lillith-lean.sh full run configures paccache/journald/snapper and cleans leftovers"

# Idempotent second run reports already configured
out2="$(LILLITH_ETC="$FAKEETC" LILLITH_SUDO="" LILLITH_DL_DIR="$FAKEDL" LILLITH_CACHE_ROOT="$FAKECACHE" LILLITH_CURRENT_BUILD=cursha PATH="$FAKEBIN:$PATH" bash "$HERE/lillith-lean.sh")"
grep -q 'already configured' <<<"$out2" || fail "second run not idempotent: $out2"
ok "lillith-lean.sh is idempotent on second run"

# Per-user install: programs just installed in ~/.local/bin are not shadows.
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\necho fresh\n' > "$HOME/.local/bin/lillith"
chmod +x "$HOME/.local/bin/lillith"
LILLITH_KEEP_BIN_DIR="$HOME/.local/bin" lillith_move_shadows >/dev/null
[[ -f $HOME/.local/bin/lillith ]] || fail "per-user install moved its own ~/.local/bin/lillith"
ok "per-user install keeps the ~/.local/bin programs it just installed"
# Without the keep dir, a stale ~/.local/bin copy is still moved aside.
rm -f "$HOME/.local/bin"/lillith.old-* 
printf '#!/bin/sh\necho stale\n' > "$HOME/.local/bin/lillith"
lillith_move_shadows >/dev/null
[[ ! -e $HOME/.local/bin/lillith ]] || fail "stale ~/.local/bin/lillith was not moved"
ok "stale ~/.local/bin/lillith is still moved when it is not the install just made"

# lillith-update downloads to a tag-specific path and checks SHA256SUMS.
UPD="$T/upd"; mkdir -p "$UPD/bin" "$UPD/cache"
cat > "$UPD/bin/curl" << 'EOF'
#!/bin/sh
out=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -D|--retry|--connect-timeout|--proto) shift 2 ;;
    -w) printf '200'; shift 2 ;;
    --url) url="$2"; shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
case "$url" in
  *SHA256SUMS) printf '%s  Lillith-Install.sh\n' "$UPD_SUM" > "$out" ;;
  *Lillith-Install.sh) printf '%s' "$UPD_BODY" > "$out" ;;
  *) echo "unexpected $url" >&2; exit 1 ;;
esac
EOF
chmod +x "$UPD/bin/curl"
# stale partial from an older tag must not be resumed
mkdir -p "$UPD/cache/lillith-install/update"
printf 'OLD-INSTALLER' > "$UPD/cache/lillith-install/update/Lillith-Install.sh"
body=$'#!/bin/sh\necho installed-new\n'
sum=$(printf '%s' "$body" | sha256sum | awk '{print $1}')
UPD_BODY="$body" UPD_SUM="$sum" PATH="$UPD/bin:$PATH" XDG_CACHE_HOME="$UPD/cache" \
  bash "$HERE/lillith-update" --tag test-build-abcdef1-arch --yes > "$UPD/out" 2>&1 || fail "update failed: $(cat "$UPD/out")"
[[ -f $UPD/cache/lillith-install/update/Lillith-Install-test-build-abcdef1-arch.sh ]] || fail "tag-specific installer path missing"
[[ $(cat "$UPD/cache/lillith-install/update/Lillith-Install.sh") == OLD-INSTALLER ]] || fail "old shared installer path was reused"
grep -q 'Checksum OK' "$UPD/out" || fail "checksum not verified: $(cat "$UPD/out")"
ok "lillith-update uses a tag-specific download and verifies the checksum"
UPD_BODY="$body" UPD_SUM="0000000000000000000000000000000000000000000000000000000000000000" PATH="$UPD/bin:$PATH" XDG_CACHE_HOME="$UPD/cache" \
  bash "$HERE/lillith-update" --tag test-build-abcdef2-arch --yes > "$UPD/bad" 2>&1 && fail "bad checksum was accepted"
grep -q 'Checksum mismatch' "$UPD/bad" || fail "mismatch not reported: $(cat "$UPD/bad")"
[[ ! -e $UPD/cache/lillith-install/update/Lillith-Install-test-build-abcdef2-arch.sh ]] || fail "bad installer was kept"
ok "lillith-update refuses an installer whose checksum does not match"

# ── consent, saved settings, and cache protection ───────────────────
LC="$T/lean-more"; mkdir -p "$LC/cache/update" "$LC/cache/old" "$LC/cache/123abcd" "$LC/dl" "$HOME/.config/lillith"
lean_run() {
  LILLITH_ETC="$FAKEETC" LILLITH_SUDO="" LILLITH_DL_DIR="$LC/dl" LILLITH_CACHE_ROOT="$LC/cache" \
    PATH="$FAKEBIN:$PATH" bash "$HERE/lillith-lean.sh" "$@" </dev/null
}
ENV_BIN="$(command -v env)"
tty_run() {
  # script allocates a pseudo-terminal so the lean step sees an interactive stdin.
  local answer="$1"; shift
  local args="" a
  for a in "$@"; do printf -v a '%q' "$a"; args+=" $a"; done
  printf '%b' "$answer" | script -qefc \
    "$ENV_BIN LILLITH_ETC='$FAKEETC' LILLITH_SUDO= LILLITH_DL_DIR='$LC/dl' LILLITH_CACHE_ROOT='$LC/cache' PATH='$FAKEBIN:$PATH' bash '$HERE/lillith-lean.sh'$args" /dev/null
}
unset LILLITH_CURRENT_BUILD
out="$(lean_run --clean-now)"
[[ -d $LC/cache/update && -d $LC/cache/old && -d $LC/cache/123abcd ]] || fail "unset build id removed installer cache: $out"
export LILLITH_CURRENT_BUILD=123abcd
out="$(lean_run --clean-now)"
[[ -d $LC/cache/update && -d $LC/cache/123abcd && ! -d $LC/cache/old ]] || fail "cache cleanup removed protected folders or kept old ones: $out"
ok "installer cache cleanup keeps update/ and the current build; unset build keeps everything"

printf '[other]\nkeep_system_lean = false\n' > "$HOME/.config/lillith/config.toml"
out="$(lean_run --dry-run --lean)"
! grep -q 'skipped' <<<"$out" || fail "another table disabled lean setup: $out"
printf '[maintenance]\nkeep_system_lean = false # off\n' > "$HOME/.config/lillith/config.toml"
: > "$LOG"
for args in --yes --lean; do
  out="$(lean_run $args)"
  grep -q 'keep_system_lean = false' <<<"$out" || fail "disabled config did not skip lean setup ($args): $out"
done
out="$(lean_run)"
grep -q 'keep_system_lean = false' <<<"$out" || fail "disabled config did not skip default lean setup: $out"
[[ ! -s $LOG ]] || fail "disabled config ran system tools"
rm "$HOME/.config/lillith/config.toml"
ok "keep_system_lean=false skips the installer lean step"

: > "$LOG"
out="$(lean_run)"
grep -q 'Configuring lean system' <<<"$out" || fail "non-interactive default did not apply: $out"
! grep -q '\[Y/n\]' <<<"$out" || fail "non-interactive run prompted: $out"
ok "non-interactive lean setup stays on by default without prompting"

if command -v script >/dev/null 2>&1; then
  : > "$LOG"
  out="$(tty_run 'n\n')"
  grep -q 'pacman-contrib' <<<"$out" && grep -q 'paccache -rk1' <<<"$out" &&
    grep -q '200 MB' <<<"$out" && grep -q 'Snapper' <<<"$out" &&
    grep -q 'shadowing' <<<"$out" || fail "prompt does not describe lean setup: $out"
  [[ $(grep -o 'Apply these lean-system settings?' <<<"$out" | wc -l) == 1 ]] || fail "expected one prompt: $out"
  grep -q 'lean-system setup skipped' <<<"$out" || fail "declining did not skip: $out"
  [[ ! -s $LOG ]] || fail "declined lean setup ran system tools"
  out="$(tty_run '\n')"
  grep -q 'Configuring lean system' <<<"$out" || fail "Enter did not apply lean setup: $out"
  out="$(tty_run '' --lean)"
  grep -q 'Configuring lean system' <<<"$out" && ! grep -q 'Apply these lean-system settings?' <<<"$out" || fail "--lean prompted or failed: $out"
  out="$(tty_run '' --yes)"
  grep -q 'Configuring lean system' <<<"$out" && ! grep -q 'Apply these lean-system settings?' <<<"$out" || fail "--yes prompted or failed: $out"
  out="$(tty_run '' --no-lean)"
  grep -q 'skipped (--no-lean)' <<<"$out" || fail "--no-lean did not skip: $out"
  ok "interactive lean setup asks once, defaults to Yes, and honors --lean, --yes and --no-lean"
else
  fail "script (util-linux) is required to test the interactive lean prompt"
fi

# The per-user installer exports its build id and passes the chosen option.
INST_SNIP="$T/install-lean.sh"
awk '/^if .*LEAN.* && -r "\$HERE\/aio\/lillith-lean.sh" /{p=1} p{print} p&&/^fi$/{exit}' "$ROOT/linux/install.sh" > "$INST_SNIP"
[[ -s $INST_SNIP ]] || fail "install.sh lean step not found"
mkdir -p "$T/fake-root/linux/aio"
cat > "$T/fake-root/linux/aio/lillith-lean.sh" <<'STUB'
echo "build=$LILLITH_CURRENT_BUILD keep=$LILLITH_KEEP_BIN_DIR args=$*"
STUB
run_inst() (
  HERE="$1"; ROOT="$2"; YES="$3"; LEAN="$4"; BIN_DIR="$T/user-bin"
  step(){ :; }; warn(){ echo "WARN $*"; }
  . "$INST_SNIP"
)
out="$(run_inst "$T/fake-root/linux" "$ROOT" 0 2 </dev/null)"
[[ $out == "build=$(git -C "$ROOT" rev-parse HEAD | cut -c1-7) keep=$T/user-bin args=--lean" ]] || fail "install.sh --lean: $out"
out="$(run_inst "$T/fake-root/linux" "$ROOT" 1 1 </dev/null)"
[[ $out == *"args=--yes" ]] || fail "install.sh --yes: $out"
out="$(run_inst "$T/fake-root/linux" "$ROOT" 0 0 </dev/null)"
[[ -z $out ]] || fail "install.sh --no-lean ran lean setup: $out"
grep -q -- '--lean) LEAN=2' "$ROOT/linux/install.sh" || fail "install.sh does not parse --lean"
ok "install.sh exports the current build and forwards lean options"

# ── packaging: helpers are installed exactly where Settings and the updater look ──
P="$T/pkg"; mkdir -p "$P"
bash "$HERE/install-maintenance.sh" system "$P"
for f in lillith-lean.sh lillith-shadows.sh lillith-update; do
  [[ -x $P/opt/lillith/launch/$f ]] || fail "system package missing $f"
  cmp -s "$HERE/$f" "$P/opt/lillith/launch/$f" || fail "system package has wrong $f"
done
[[ $(readlink "$P/usr/bin/lillith-lean") == /opt/lillith/launch/lillith-lean.sh ]] || fail "lillith-lean link"
[[ $(readlink "$P/usr/bin/lillith-update") == /opt/lillith/launch/lillith-update ]] || fail "lillith-update link"
[[ $(readlink "$P/opt/lillith/bin/lillith-lean") == /opt/lillith/launch/lillith-lean.sh ]] || fail "/opt lillith-lean link"
[[ $(readlink "$P/opt/lillith/bin/lillith-update") == /opt/lillith/launch/lillith-update ]] || fail "/opt lillith-update link"
grep -Fq 'bash linux/aio/install-maintenance.sh system "$pkgdir"' "$ROOT/linux/PKGBUILD" || fail "PKGBUILD does not install maintenance helpers"
grep -Fq '"/usr/bin/lillith-lean"' "$ROOT/crates/lillith-settings-gui/src/tabs/about.rs" || fail "Settings lean lookup changed"
grep -Fq '"/opt/lillith/launch/lillith-lean.sh"' "$ROOT/crates/lillith-settings-gui/src/tabs/about.rs" || fail "Settings /opt lean lookup changed"
grep -Fq '"/usr/bin/lillith-update"' "$ROOT/crates/lillith-setup/src/update.rs" || fail "updater lookup changed"
grep -Fq '"/opt/lillith/launch/lillith-update"' "$ROOT/crates/lillith-setup/src/update.rs" || fail "/opt updater lookup changed"
ok "Arch package installs lean, shadows and update helpers at the paths the app uses"

U="$T/per user"
bash "$HERE/install-maintenance.sh" user "$U/bin" "$U/data"
for f in lillith-lean.sh lillith-shadows.sh lillith-update; do
  [[ -x $U/data/launch/$f ]] || fail "per-user install missing $f"
done
for pair in lillith-lean:lillith-lean.sh lillith-update:lillith-update lillith-shadows.sh:lillith-shadows.sh; do
  link="${pair%%:*}"; target="${pair#*:}"
  [[ $(readlink -f "$U/bin/$link") == "$(readlink -f "$U/data/launch/$target")" ]] || fail "per-user link $pair"
done
grep -Fq 'bash "$HERE/aio/install-maintenance.sh" user "$BIN_DIR" "$DATA_DIR"' "$ROOT/linux/install.sh" || fail "install.sh does not install maintenance helpers"
grep -Fq 'dir.join("lillith-lean")' "$ROOT/crates/lillith-settings-gui/src/tabs/about.rs" || fail "Settings does not look for per-user lean helper"
grep -Fq 'dir.join("lillith-update")' "$ROOT/crates/lillith-setup/src/update.rs" || fail "updater does not look for per-user helper"
out="$(LILLITH_ETC="$FAKEETC" LILLITH_SUDO="" LILLITH_DL_DIR="$LC/dl" LILLITH_CACHE_ROOT="$LC/cache" LILLITH_KEEP_BIN_DIR="$U/bin" PATH="$FAKEBIN:$PATH" bash "$U/bin/lillith-lean" --clean-now --dry-run </dev/null)"
! grep -q 'lillith-shadows.sh not found' <<<"$out" || fail "per-user lean helper cannot find shadows: $out"
"$U/bin/lillith-update" --help >/dev/null || fail "per-user lillith-update does not run"
ok "per-user install installs lean, shadows and update helpers that Settings and the updater find"

# Updater refuses hostile redirects before contacting them.
cat > "$UPD/bin/curl" <<'STUB'
#!/bin/sh
echo "$*" >> "$UPD_CALLS"
out=""; headers=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -D) headers="$2"; shift 2 ;;
    --url) url="$2"; shift 2 ;;
    *) shift ;;
  esac
done
case "$url" in
  https://github.com/*/SHA256SUMS) printf '%s  Lillith-Install.sh\n' "$UPD_SUM" > "$out"; printf 200 ;;
  https://github.com/*) printf 'HTTP/1.1 302 Found\r\nLocation: %s\r\n\r\n' "$UPD_REDIRECT" > "$headers"; printf '<a>redirect</a>' > "$out"; printf 302 ;;
  https://release-assets.githubusercontent.com/*) printf '%s' "$UPD_BODY" > "$out"; printf 200 ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$UPD/bin/curl"
export UPD_CALLS="$UPD/calls"
: > "$UPD_CALLS"
UC="$UPD/cache2"; mkdir -p "$UC/lillith"
upd_run() {
  UPD_BODY="$body" UPD_SUM="$sum" PATH="$UPD/bin:$PATH" XDG_CACHE_HOME="$UC" \
    bash "$HERE/lillith-update" --tag test-build-abcdef3-arch --yes
}
UPD_REDIRECT='https://evil.example/Lillith-Install.sh'; export UPD_REDIRECT
if upd_run > "$UPD/evil" 2>&1; then fail "hostile redirect was accepted"; fi
grep -q 'Refusing disallowed download URL' "$UPD/evil" || fail "hostile redirect: $(cat "$UPD/evil")"
! grep -q 'evil.example' "$UPD/calls" || fail "curl contacted the hostile host"
(
  eval "$(sed -n '/^allowed_download_url() {/,/^}/p' "$HERE/lillith-update")"
  for good in 'https://github.com/a' 'https://objects.githubusercontent.com/a?b=c' 'https://release-assets.githubusercontent.com/a'; do
    allowed_download_url "$good" || exit 1
  done
  for bad in 'http://github.com/a' 'https://github.com.evil.example/a' 'https://github.com@evil.example/a' 'https://evil.example/a' 'file:///tmp/a' 'https://github.com:8443/a'; do
    if allowed_download_url "$bad"; then echo "accepted $bad"; exit 1; fi
  done
) || fail "lillith-update URL validation"
ok "lillith-update refuses non-GitHub download URLs and redirects"

UPD_REDIRECT='https://release-assets.githubusercontent.com/signed?x=1'
printf '{"last_check_epoch":1,"available":{"tag_name":"test-build-abcdef3-arch"}}\n' > "$UC/lillith/update-check.json"
printf '[maintenance]\nkeep_system_lean = false\n' > "$HOME/.config/lillith/config.toml"
body=$'#!/bin/sh\necho "args=$* build=$LILLITH_CURRENT_BUILD"\n'
sum=$(printf '%s' "$body" | sha256sum | awk '{print $1}')
out="$(upd_run 2>&1)" || fail "allowed redirect failed: $out"
grep -q 'args=--yes --no-lean build=abcdef3' <<<"$out" || fail "updater did not forward disabled lean setting: $out"
grep -q '"available": null' "$UC/lillith/update-check.json" || fail "update notice remained after successful update"
rm "$HOME/.config/lillith/config.toml"
ok "lillith-update follows GitHub redirects, skips disabled lean setup, and clears the update notice"
echo "# $pass passed"
