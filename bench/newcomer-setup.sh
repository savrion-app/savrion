#!/usr/bin/env bash
# Only for a test branch, never to merge. On windows-2022: makes setup with three programs of Windows in the place of Savrion's
# (setup.nsi is the real one, with its test folder for the chats), opens it, reads its first page, and installs nothing.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub'; exit 1; }
mkdir -p out; T="$(cygpath -m "$RUNNER_TEMP")"; mkdir -p "$T/programs" "$T/chats"
python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 pillow
curl -fsSL --retry 3 -o "$T/nsis.zip" https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip
echo "ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8  $T/nsis.zip" | sha256sum --check --strict
powershell -NoProfile -Command "Expand-Archive '$T/nsis.zip' '$T/nsis' -Force"
MAKENSIS="$(cygpath -m "$(find "$T/nsis" -name makensis.exe | awk '{ print length, $0 }' | sort -n | head -1 | cut -d' ' -f2-)")"; export MAKENSIS
for f in savrion savrion-engine savrion-dictation; do cp /c/Windows/System32/whoami.exe "$T/programs/$f.exe"; done
node packaging/build.mjs --with "$T/programs" --try "$T/chats"
node bench/newcomer-setup.mjs target/packaging/Savrion-*-setup-try.exe "$(cygpath -m "$PWD")/out"
