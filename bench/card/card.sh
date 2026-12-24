#!/usr/bin/env bash
# Only a try-out, never to merge: bash bench/card/card.sh <x11|wayland>, on a machine of GitHub without a graphics card.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
KIND=$1; OUT="$PWD/out"; mkdir -p "$OUT"; export CARGO_INCREMENTAL=0
sudo apt-get install -yq --no-install-recommends libssl-dev libxdo-dev libayatana-appindicator3-dev webkit2gtk-driver xvfb xauth openbox xdotool imagemagick dbus \
  libegl1 libgl1 libgles2 libgl1-mesa-dri libegl-mesa0 fonts-dejavu-core sway grim >/dev/null
{ ls -la /dev/dri || true; lspci 2>/dev/null | grep -i 'vga\|display\|3d' || true; id; dpkg -s libwebkit2gtk-4.1-0 | grep ^Version; } 2>&1 | tee "$OUT/machine.txt"
cargo test --release --locked -p savrion linux_drawing -- --nocapture 2>&1 | tee "$OUT/unit.txt" | grep -a 'test \|paints:\|error' || true
grep -aq 'test result: ok' "$OUT/unit.txt"
cargo build --release --locked -j 4 -p engine -p savrion --bins
mkdir -p programs; cp target/release/savrion target/release/savrion-engine programs/
cat > "$RUNNER_TEMP/rounds.sh" <<'R'
for round in 1 2; do for way in now auto own; do timeout 420 node bench/card/card.mjs programs out $way $round || echo "$way $round broke" | tee -a out/broke.txt; pkill -f WebKitWebDriver || true; sleep 5; done; done
R
export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d)
if [ "$KIND" = x11 ]; then
  printf 'openbox &\nsleep 1\nbash %s\n' "$RUNNER_TEMP/rounds.sh" > "$RUNNER_TEMP/s.sh"
  env -u WAYLAND_DISPLAY GDK_BACKEND=x11 xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$RUNNER_TEMP/s.sh"
else
  printf 'xwayland disable\noutput * resolution 1600x1000\nfor_window [title="Savrion"] floating enable\n' > "$RUNNER_TEMP/sway.conf"
  export GDK_BACKEND=wayland WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1; unset DISPLAY
  cat > "$RUNNER_TEMP/s.sh" <<R
sway -c $RUNNER_TEMP/sway.conf > out/sway.txt 2>&1 &
for i in \$(seq 50); do W=\$(ls $XDG_RUNTIME_DIR | grep -m1 '^wayland-[0-9]*\$') && break; sleep .2; done
export WAYLAND_DISPLAY=\$W; echo "display \$W"; bash $RUNNER_TEMP/rounds.sh
R
  dbus-run-session -- bash "$RUNNER_TEMP/s.sh"
fi
# How much of each picture differs from `now` of round 1, for more than 3% of a colour. `now` of round 2 shows what differs by itself.
( cd "$OUT"; for f in now-1/*.png; do n=$(basename "$f"); for o in now-2 auto-1 auto-2 own-1 own-2; do [ -f "$o/$n" ] || continue; printf '%s %s ' "$n" "$o"; compare -metric AE -fuzz 3% "$f" "$o/$n" "diff-$o-$n" 2>&1 || true; echo; done; done ) | tee "$OUT/differ.txt"
[ ! -f "$OUT/broke.txt" ]
