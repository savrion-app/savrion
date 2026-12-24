#!/usr/bin/env bash
# Only for a test branch, never to merge. A long run in the real window with pretend agents, on a machine of GitHub.
# From the top of the repository: MINUTES=15 CHATS=16 SLEEP=45000 RESTS=3 bash bench/soak/soak.sh        a round that shows that it works
#                                 MINUTES=235 bash bench/soak/soak.sh                                     the long one
# Results: out/, with the tables in out/report.txt. It only fails when the run itself broke: faults of Savrion are in the report.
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
# Quit stands in the tray, which a test has not. So this one build looks for a file and then does what the tray does. Nothing else is changed.
$( command -v python3 || command -v python ) bench/soak/quit-seam.py
git diff --stat
cargo build --release --locked -j 4 -p engine -p savrion --bins
git checkout -- apps/desktop/src/main.rs
mkdir -p "$TOP/programs"; cp "target/release/savrion$end" "target/release/savrion-engine$end" "$TOP/programs/"; chmod +x "$TOP"/programs/*
export SOAK_QUIT=1
if [ "$RUNNER_OS" = Windows ]; then
  python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 Pillow
  powershell -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force' || true
  node bench/soak/soak.mjs programs out || echo 'The run broke' | tee -a "$OUT/broke.txt"
else
  cat > "$RUNNER_TEMP/session.sh" <<'SESSION'
openbox &
node bench/soak/soak.mjs programs out || echo 'The run broke' | tee -a out/broke.txt
SESSION
  export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d)
  # `python` of the setup has no psutil, the one of the system does.
  mkdir -p "$RUNNER_TEMP/bin"; ln -sf /usr/bin/python3 "$RUNNER_TEMP/bin/python"; export PATH="$RUNNER_TEMP/bin:$PATH"
  # The engine of WebKit ends a script that goes on for 10 seconds. Then the page lives on and can say what it was.
  if [ -n "${TRACE:-}" ]; then export JSC_watchdog=10000; fi
  xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$RUNNER_TEMP/session.sh"
fi
node bench/soak/report.mjs out | tee "$OUT/report.txt"
[ ! -f "$OUT/broke.txt" ]
