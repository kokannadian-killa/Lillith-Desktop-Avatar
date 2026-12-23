# Windows one-file setup: current recipe (batch71 857d55e, batch74 aa1567a)
Everything on the box (setup-build/, win74/) can be deleted; rebuild from this folder:
1. Worktree at the target SHA (sparse, no assets/generated for the build), then cross-build the exes:
   rel-b74-win.sh (edit FULL / dirs) under `flock /tmp/lillith-cargo.lock`, with a df watchdog.
2. Tools: wine-stable 11.0.0.0~trixie-1 debs from dl.winehq.org/wine-builds/debian/pool/main/w/wine/ (amd64 + i386 + base),
   extract with dpkg-deb -x into win74/tools/wine11. i386 libs needed on the box: libc6 libx11-6 libxext6 libxrender1
   libxrandr2 libxi6 libxcursor1 libxfixes3 libxcomposite1 libxinerama1 libfreetype6 libfontconfig1 libgnutls30t64 (all :i386).
   Inno Setup 6.7.3 from github.com/jrsoftware/issrc/releases/download/is-6_7_3/innosetup-6.7.3.exe:
   `xvfb-run -a wine innosetup-6.7.3.exe /VERYSILENT /CURRENTUSER /DIR='C:\iscc'` (env.sh sets WINEPREFIX).
3. Third-party payload (python, ffmpeg, llama b11829, voice, rembg): download the previous test-build-*-setup
   (exe + .bin + SHA256SUMS) into win74/prev, run inst-stream.py (wine install main+voice, deletes slices as setup
   passes them), then move C:\lil74 -> stage/app, AppData/Local/Lillith/voice -> stage/voice, drop unins* and assets/generated.
4. Check out assets/generated in the worktree; FULL=<sha> stage.sh (hardlinks art, refreshes exes/icons/tools/docs, voice freshness).
5. stream.py (SHA7/FULL/TREE env): 2-pass ISCC, slices hashed/verified/uploaded to a draft one by one (~100 MB disk),
   pauses ISCC while free < 8e9+0.2G. lillith.iss includes lildl.iss which includes slices-init.iss (written by stream.py).
6. Smoke: download slices next to a copy of the exe, wine-run setup until the log says "All data files verified.".
7. Upload exe + INSTALL-windows-setup.md (template ../INSTALL-windows-setup.md with N/GB) + SHA256SUMS.txt, then
   `gh release edit TAG --draft=false --prerelease`.
