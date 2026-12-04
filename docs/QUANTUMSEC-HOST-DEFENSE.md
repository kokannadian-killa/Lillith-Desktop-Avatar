# QuantumSec host defense

QuantumSec watches the device Lillith runs on for system and root-level
invasions, explains each finding in plain words with a severity
(INFO / LOW / MEDIUM / HIGH / CRITICAL), and offers fixes. Rules on every
platform:

- **Local only.** No network, no telemetry. Baseline, findings, backups and
  the audit log stay on the device under the Biotek data home
  (`.biotek/quantumsec/host-defense/`; never the legacy aether name).
- **Read-only detection.** Scanning never changes anything.
- **Every change needs your tap / click** on a dialog that shows the exact
  command. Nothing is deleted by default.
- **Append-only audit log** of every fix attempt (refused, applied, failed,
  undone), and **undo for the last fix**.

| Platform | Status |
|---|---|
| Android | **Implemented** (this document, below) |
| Arch Linux | In progress on branch `feat/qsec-host-defense` (paused for the Android priority) |
| Windows | Planned |

## Android

Code: `android/app/src/com/kokannadian/lillith/qsec/`. Open it from Lillith's
long-press menu → **Security (QuantumSec)**.

### What it detects

Root and system-invasion signs (checked on every scan, no baseline needed):

| Check | Severity |
|---|---|
| `su` binaries in the usual places (`/system/xbin/su`, `/sbin/su`, …) | CRITICAL |
| Magisk traces (files, mounts) and root-manager apps (Magisk, SuperSU, KingRoot, …) | HIGH |
| KernelSU / APatch traces | HIGH |
| `ro.secure=0` | CRITICAL |
| `ro.debuggable=1` | HIGH |
| `test-keys` build | MEDIUM |
| Unlocked bootloader (`ro.boot.verifiedbootstate=orange`, `ro.boot.flash.locked=0`, `vbmeta.device_state=unlocked`) | HIGH |
| Verified boot `red` / `yellow` | CRITICAL / MEDIUM |
| dm-verity disabled / logging | HIGH |
| `/`, `/system`, `/vendor`, `/product` mounted read-write | HIGH |
| SELinux Permissive / Disabled | CRITICAL |
| USB debugging on | MEDIUM |

Risky grants (compared with the baseline; already-present ones are reported
at a lower severity, new ones higher):

| Check | Known / new |
|---|---|
| Device admin apps | MEDIUM / HIGH |
| Enabled accessibility services | MEDIUM / HIGH |
| Draw-over-other-apps (overlay) grants | LOW / MEDIUM |
| Install-unknown-apps grants | MEDIUM / HIGH |
| Apps installed after the baseline (MEDIUM when they already hold SMS, call log, mic, camera, location, contacts… permissions) | LOW / MEDIUM |
| Sensitive dangerous permissions granted after the baseline to a known app | MEDIUM |

Lillith's own overlay permission is skipped (she needs it to be on screen).

**Baseline:** made on the first scan and saved locally to
`files/.biotek/quantumsec/host-defense/baseline.properties`. **Reset
baseline** takes a new one after you've reviewed the findings.

### Fixes

1. **Settings links (no root, always offered).** The button opens the exact
   screen: Accessibility settings, *Display over other apps* for that app,
   *Install unknown apps* for that app, App info / permissions, Device admin
   apps (Security settings), Developer options, or the system **uninstall**
   dialog. Lillith changes nothing herself; you make the change on Android's
   own screen.
2. **Root fixes (only on a rooted device, optional).** Offered only when
   su / Magisk / KernelSU is present. Tapping one opens a **BLOOD SEAL**
   dialog showing the exact `su -c '…'` command, what backup is kept and the
   undo command. Only the **Run** tap creates the single-use confirm token,
   bound to that exact plan. Then:
   - the previous value and undo command are written to `backups/<id>.txt`,
   - the command runs (`su -c`, 30 s limit),
   - `audit.log` gets one appended line (time, event, id, label, exact
     command, result), and
   - **Undo last root fix** (again behind its own dialog and tap) runs the
     recorded undo.

   | Root fix | Command | Undo |
   |---|---|---|
   | Turn off one accessibility service | `settings put secure enabled_accessibility_services '<others>'` | put the old value back |
   | Revoke overlay | `appops set <pkg> SYSTEM_ALERT_WINDOW ignore` | `… allow` |
   | Revoke install-unknown | `appops set <pkg> REQUEST_INSTALL_PACKAGES ignore` | `… allow` |
   | Disable an app (never uninstall) | `pm disable-user --user 0 <pkg>` | `pm enable --user 0 <pkg>` |
   | Remove a device admin | `dpm remove-active-admin --user 0 <component>` | none (re-activate from the app); Android may refuse for non-test admins |
   | SELinux enforcing | `setenforce 1` | `setenforce 0` |
   | USB debugging off | `settings put global adb_enabled 0` | `… 1` |

   Package and component names are checked against `[A-Za-z0-9._/$]` before
   they go into a command.

### Limits (honest)

- An app **without root can't remove root-level malware**. On a non-rooted
  phone Lillith detects and links you to the right screen; for a real
  root compromise the fix is a backup and a re-flash of official firmware.
- Android hides some paths (e.g. `/data/adb`) and some properties from apps;
  those checks read as "absent". A rootkit that hides itself well may not be
  visible to an unprivileged app.
- The scan runs when you open the Security screen or tap **Scan now**; there
  is no background monitor on Android yet (keeps idle use at zero).
- Findings are explained on the Security screen; the chat bubble doesn't
  speak them yet.
- Needs `QUERY_ALL_PACKAGES` to see other apps (added to the manifest; the
  app still has no INTERNET permission).

### Tests

`android/qsec-tests.sh` (JVM, fake device, no phone, no network): every
detector, baseline round trip, deep-link targets, root fixes offered only on
a rooted device, no fix without a tap token, token bound to one plan and
single use, rooted gate, backup before run, undo, failed command, and the
append-only audit counts. With `ORT_AAR` set it also compiles the whole app
against `android.jar`.

```
JAVA_HOME=… ANDROID_HOME=… ORT_AAR=…/onnxruntime-android-1.31.0.aar android/qsec-tests.sh
```

## Arch Linux (in progress)

Branch `feat/qsec-host-defense` (`crates/lillith-quantumsec/src/host/`):
baseline, detectors (kernel modules and taint, hidden pids vs `kill(pid,0)`,
`ld.so.preload` / `LD_PRELOAD`, passwd / shadow / sudoers, SUID/SGID,
systemd / cron / rc persistence, listeners, deleted or /tmp binaries,
authorized_keys, critical binary hashes and `pacman -Qkk`, auth-failure
bursts) and consent-gated remedies through pkexec. Not yet gate-checked;
resumes after the Android slice.

## Windows (planned)

Run keys, services, scheduled tasks, new admins and Defender status.
