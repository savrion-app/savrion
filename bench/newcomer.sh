#!/usr/bin/env bash
# Only for a test branch, never to merge. Run it from the top of the repository, on windows-2022 (on windows-2025 the web view never
# opens its debugging port). The page and Rust are ready before this.
#   bash bench/newcomer.sh [chapter ...]     install nothing claude codex folders close; none: all of them
# It builds the real installer with packaging/build.mjs, then walks. Pictures and walk.md are in ./out.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] && [ "${RUNNER_OS:-}" = Windows ] || { echo 'Only on a Windows machine of GitHub'; exit 1; }
OUT="$(cygpath -m "$PWD")/out"; TEMP_DIR="$(cygpath -m "$RUNNER_TEMP")"; mkdir -p "$OUT"
python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 pillow
# The NSIS of the release, with the same check as release.yml.
curl -fsSL --retry 3 -o "$TEMP_DIR/nsis.zip" https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip
echo "ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8  $TEMP_DIR/nsis.zip" | sha256sum --check --strict
powershell -NoProfile -Command "Expand-Archive '$TEMP_DIR/nsis.zip' '$TEMP_DIR/nsis' -Force"
MAKENSIS="$(cygpath -m "$(find "$TEMP_DIR/nsis" -name makensis.exe | awk '{ print length, $0 }' | sort -n | head -1 | cut -d' ' -f2-)")"; export MAKENSIS
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct); export SOURCE_DATE_EPOCH
node packaging/build.mjs 2>&1 | tee "$OUT/build.txt" | grep -v '^ *Compiling' || { tail -40 "$OUT/build.txt"; exit 1; }
SETUP=$(ls target/packaging/Savrion-*-setup.exe); sha256sum "$SETUP" | tee "$OUT/setup.txt"
# A person has a larger screen than the runner. When this doesn't work the walk makes do.
powershell -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force' || true
node bench/newcomer.mjs "$SETUP" "$OUT" "$@"
