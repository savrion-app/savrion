#!/usr/bin/env bash
# Only a try-out, never to merge: bash bench/words/words.sh <old commit>, on a machine of GitHub. This checkout is the new version.
set -uo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
OUT="$PWD/out"; mkdir -p "$OUT" new old; export CARGO_INCREMENTAL=0 OLD=$1
sudo apt-get install -yq --no-install-recommends libssl-dev libxdo-dev libayatana-appindicator3-dev webkit2gtk-driver xvfb xauth openbox xdotool imagemagick dbus libegl1 libgl1 libgles2 libgl1-mesa-dri libegl-mesa0 fonts-dejavu-core >/dev/null
cargo build --release --locked -j 4 -p engine -p savrion --bins || exit 1
cp target/release/savrion target/release/savrion-engine new/
git fetch -q --depth 1 origin "$OLD" && git worktree add -q --detach ../before "$OLD" || exit 1
( cd ../before && npm --prefix ui ci --no-audit --no-fund >/dev/null && npm --prefix ui run build >/dev/null && cargo build --release --locked -j 4 -p engine -p savrion --bins ) || exit 1
cp ../before/target/release/savrion ../before/target/release/savrion-engine old/
sha256sum new/* old/* | tee "$OUT/programs.txt"
printf 'openbox &\nsleep 1\nnode bench/words/words.mjs new out new 30\nnode bench/words/words.mjs old out old 30\n' > "$RUNNER_TEMP/s.sh"
export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d)
xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$RUNNER_TEMP/s.sh" 2>&1 | tee "$OUT/run.txt"
grep RESULT "$OUT/run.txt"; grep -q 'RESULT new: message box lost 0 of 30, file lost 0 of 30, starts that went wrong \[\]' "$OUT/run.txt"
