#!/usr/bin/env bash
# Only for a test branch, never to merge. What the memory of the page is made of, in the real window, on a machine of GitHub.
# bash bench/grow/grow.sh, with WebKit or Savrion settings in front
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
TOP="$PWD"; OUT="$TOP/out"; mkdir -p "$OUT"; export CARGO_INCREMENTAL=0 GIT_CONFIG_NOSYSTEM=1
end=''; [ "$RUNNER_OS" = Windows ] && end=.exe
if [ "$RUNNER_OS" = Linux ]; then
  sudo apt-get update -q
  sudo apt-get install -yq --no-install-recommends libssl-dev libxdo-dev libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev \
    webkit2gtk-driver xvfb xauth openbox xdotool imagemagick dbus gdb libegl1 libgl1 libgles2 libgl1-mesa-dri libegl-mesa0 fonts-dejavu-core python3-psutil
fi
[ -f ui/dist/index.html ] || npm --prefix ui run build
# The demo as the page of the real window.
if [ -n "${DEMO:-}" ]; then (cd ui && npx vite build --mode demo --outDir dist --emptyOutDir --logLevel warn); cp bench/grow/clock.js ui/dist/assets/clock.js; sed -i 's#<head>#<head><script src="./assets/clock.js"></script>#' ui/dist/index.html; grep -c clock.js ui/dist/index.html; fi

git diff --stat
cargo build --release --locked -j 4 -p engine -p savrion --bins
mkdir -p "$TOP/programs"; cp "target/release/savrion$end" "target/release/savrion-engine$end" "$TOP/programs/"; chmod +x "$TOP"/programs/*
if [ "$RUNNER_OS" = Windows ]; then
  python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 Pillow
  powershell -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force' || true
  node bench/grow/${SCRIPT:-grow}.mjs programs out || echo 'The run broke' | tee -a "$OUT/broke.txt"
else
  cat > "$RUNNER_TEMP/session.sh" <<'SESSION'
openbox &
node bench/grow/${SCRIPT:-grow}.mjs programs out || echo 'The run broke' | tee -a out/broke.txt
SESSION
  export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d)
  # `python` of the setup has no psutil, the one of the system does.
  mkdir -p "$RUNNER_TEMP/bin"; ln -sf /usr/bin/python3 "$RUNNER_TEMP/bin/python"; export PATH="$RUNNER_TEMP/bin:$PATH"

  xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$RUNNER_TEMP/session.sh"
fi
cat "$OUT"/*.txt
[ ! -f "$OUT/broke.txt" ]
