#!/usr/bin/env bash
# Only for a test branch, on a machine of GitHub.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
mkdir -p out programs; export GIT_CONFIG_NOSYSTEM=1
cargo build --release --locked -j 4 -p engine -p savrion --bins
cp target/release/savrion.exe target/release/savrion-engine.exe programs/
(cd ui && npm run demo)
powershell -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force' || true
node bench/still/still.mjs programs out; rm -f out/fill*
