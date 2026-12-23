#!/usr/bin/env bash
# Measures Savrion on a Mac or on Linux, on a machine of GitHub. From the top of the repository:
#   bash bench/speed.sh build                     the programs of this commit, to out/programs
#   bash bench/speed.sh trial start,rest          the meter itself, in minutes: the released version against itself
#   bash bench/speed.sh start:10,cold:8           the released version against from/programs (made by build), in so many rounds of four windows
# Parts: start, cold, rest, zero, ours, asks, layers, behind, still, mic, looks, use, word, one, five, many. What each measures stands in speed.mjs. Results: out/.
# Every part runs also when one before it failed.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
TOP=$PWD; OUT="$TOP/out"; mkdir -p "$OUT"; TAG=${TAG:-v0.1.2}
mac() { [ "$(uname -s)" = Darwin ]; }
win() { [ "${RUNNER_OS:-}" = Windows ]; }
# A Mac has shasum, Git for Windows only the other.
SUM='shasum -a 256'; command -v shasum > /dev/null || SUM=sha256sum
EXE=; if win; then EXE=.exe; TOP=$(cygpath -m "$TOP"); OUT=$TOP/out; fi

if [ "$1" = build ]; then
  # Only here for the build: the empty window of the zero line, by the same Tauri.
  if win; then mkdir -p apps/desktop/src/bin; cp bench/zero-line.rs apps/desktop/src/bin/
  elif mac; then export MACOSX_DEPLOYMENT_TARGET=13.3; else sudo apt-get install --yes --no-install-recommends libssl-dev libxdo-dev libayatana-appindicator3-dev; fi
  cargo build --release --locked -j 4 -p engine -p savrion --bins
  mkdir -p "$OUT/programs"; cp "target/release/savrion$EXE" "target/release/savrion-engine$EXE" "$OUT/programs/"
  if win; then cp target/release/zero-line.exe "$OUT/programs/"; rm -r apps/desktop/src/bin; fi
  git log -1 --format='%H %s' > "$OUT/programs/commit.txt"; ls -l "$OUT/programs"; exit
fi
export TRIAL=0; if [ "$1" = trial ]; then TRIAL=1; shift; fi
PARTS=$1

# ---------- The programs
if mac; then
  # Short, because a socket has a name of at most 104 letters there.
  TMPDIR=$(mktemp -d /private/tmp/sm.XXXXXX); export TMPDIR
  FILE="Savrion-macos-$([ "$(uname -m)" = arm64 ] && echo arm64 || echo x64).tar.gz"
elif win; then FILE="Savrion-${TAG#v}-setup.exe"; else FILE=Savrion-linux-x64.tar.gz; fi
if win; then WORK=$(cygpath -m "$(mktemp -d "$(cygpath -u "$RUNNER_TEMP")/w.XXXXXX")"); else WORK=$(mktemp -d "${TMPDIR:-/tmp}/w.XXXXXX"); fi; mkdir "$WORK/released" "$WORK/programs" "$WORK/programs/old" "$WORK/programs/new"
for name in "$FILE" SHA256SUMS.txt; do
  curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$WORK/released/$name" "$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/releases/download/$TAG/$name"
done
(cd "$WORK/released" && grep -E " [ *]?$FILE\$" SHA256SUMS.txt | $SUM --check)
# The setup program is only unpacked, never run.
if win; then 7z e -y -r "-o$WORK/released/Savrion" "$WORK/released/$FILE" savrion.exe savrion-engine.exe > "$OUT/unpacked.txt"; else tar -xzf "$WORK/released/$FILE" -C "$WORK/released"; fi
# Built in this job, or by another run.
NEW=from/programs; [ -d "$NEW" ] || NEW="$OUT/programs"
if [ "$TRIAL" = 1 ]; then METER_PAIR="old and new are both $TAG as released: every difference is noise."
elif [ ! -d "$NEW" ]; then METER_PAIR="old: $TAG as released. The others by the name of their commit."
else METER_PAIR="old: $TAG as released. new: $(cat "$NEW/commit.txt")."; chmod +x "$NEW/savrion$EXE" "$NEW/savrion-engine$EXE"; fi
export METER_PAIR
for v in old new ${METER_BUILT:-}; do
  if mac; then
    to="$WORK/programs/$v"; cp -R "$WORK/released/Savrion.app" "$to/"; at="$to/Savrion.app/Contents/MacOS"
  else to="$WORK/programs/$v"; cp -R "$WORK/released/Savrion/." "$to/"; at="$to"; fi
  if [ "$v" = new ] && [ "$TRIAL" = 0 ] && [ -d "$NEW" ]; then cp "$NEW/savrion$EXE" "$NEW/savrion-engine$EXE" "$at/"; fi
  # Built by halves.sh, each in a folder with the name of its commit.
  case $v in c*) cp "$OUT/built/$v/savrion$EXE" "$OUT/built/$v/savrion-engine$EXE" "$at/";; esac
  if mac; then
    # The same signature for both. A copy out of its app needs one of its own.
    mkdir "$to/bare"; cp "$at/savrion" "$at/savrion-engine" "$to/bare/"; codesign --force --sign - "$to/bare/savrion" "$to/bare/savrion-engine"
    codesign --force --deep --sign - "$to/Savrion.app"
  fi
done
# An engine that begins half a second later (`mic`): the window starts this script in its place.
if [ "$(uname -s)" = Linux ]; then for v in old new; do
  [ -f "$WORK/programs/$v/savrion-engine" ] || continue; to="$WORK/programs/$v-late"; cp -R "$WORK/programs/$v" "$to"; mv "$to/savrion-engine" "$to/savrion-engine-late"
  printf '#!/bin/sh\nsleep 0.5\nexec "$(dirname "$0")/savrion-engine-late" "$@"\n' > "$to/savrion-engine"; chmod +x "$to/savrion-engine"
done; fi
# ---------- What measures
if mac; then
  METER_SYSTEM="macOS $(sw_vers -productVersion) on $(uname -m)"
  clang -O1 -Wall -Wextra -Wno-unused-parameter -fobjc-arc -dynamiclib -framework WebKit -framework AppKit -o "$WORK/meter.dylib" bench/meter.m
  clang -Wall -Wextra -Wno-unused-parameter -fobjc-arc -dynamiclib -framework WebKit -framework AppKit -o "$WORK/drive.dylib" ui/test/window/mac-drive.m
  clang -O1 -Wall -Wextra -o "$WORK/procs" bench/procs.c
  mkdir "$WORK/programs/empty"; clang -O1 -Wall -Wextra -fobjc-arc -framework WebKit -framework AppKit -o "$WORK/programs/empty/savrion" bench/empty.m
  export METER_LIBRARY="$WORK/meter.dylib" SAVRION_DRIVE_LIBRARY="$WORK/drive.dylib" METER_PROCS="$WORK/procs"
elif win; then
  METER_SYSTEM="Windows $(powershell -NoProfile -Command '(Get-CimInstance Win32_OperatingSystem).Version' | tr -d '\r')"
  python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 Pillow
  mkdir "$WORK/programs/empty"; cp "$NEW/zero-line.exe" "$WORK/programs/empty/savrion.exe"
else
  METER_SYSTEM="$(. /etc/os-release && echo "$PRETTY_NAME") on $(uname -m)"
  sudo apt-get update -qq
  sudo apt-get install --yes -qq --no-install-recommends webkit2gtk-driver xvfb xauth openbox xdotool imagemagick dbus dbus-x11 \
    libegl1 libgl1 libgles2 libgl1-mesa-dri libegl-mesa0 fonts-dejavu-core libsecret-1-0 libwebkit2gtk-4.1-0 libayatana-appindicator3-1 libxdo3 \
    librsvg2-common libxdamage-dev gstreamer1.0-plugins-base gstreamer1.0-plugins-good > "$OUT/apt.txt"
  gcc -O1 -Wall -Wextra -shared -fPIC -o "$WORK/meter.so" bench/meter.c -ldl
  mkdir "$WORK/programs/empty"; gcc -O1 -Wall -Wextra -o "$WORK/programs/empty/savrion" bench/empty.c -l:libwebkit2gtk-4.1.so.0 -l:libgtk-3.so.0 -l:libgobject-2.0.so.0
  gcc -O1 -Wall -Wextra -o "$WORK/frames" bench/frames.c -lXdamage -lX11
  export METER_LIBRARY="$WORK/meter.so" METER_FRAMES="$WORK/frames"
fi
export METER_SYSTEM
{
  echo "$METER_SYSTEM"; echo "$METER_PAIR"; node --version
  if mac; then sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize kern.hv_vmm_present; system_profiler SPDisplaysDataType; uptime
  elif win; then powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).Name; [Environment]::ProcessorCount; (Get-CimInstance Win32_VideoController).Name; (Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}").pv'
  else lscpu | grep -E 'Model name|^CPU\(s\)|Hypervisor'; free -m; dpkg-query --show libwebkit2gtk-4.1-0 libgl1-mesa-dri; fi
  (cd "$WORK/programs" && find . -name 'savrion*' -type f -exec $SUM {} + && find . -name 'savrion*' -type f -exec ls -l {} +)
} 2>&1 | tee "$OUT/machine.txt"

# A new Mac of GitHub first reads its whole disk for Spotlight. With that going on nothing can be measured, so this waits until it's calm.
if mac; then
  sudo mdutil -a -i off > /dev/null || true; idle=0
  for i in $(seq 1 60); do
    idle=$(top -l 2 -n 0 -s 5 | awk '/^CPU usage/ { v = $7 } END { print int(v) }')
    echo "$(date +%T) idle: $idle %, load: $(sysctl -n vm.loadavg)" | tee -a "$OUT/calm.txt"
    [ "$idle" -ge 88 ] && break; sleep 10
  done
  ps -Aceo pcpu,comm -r | head -8 | tee -a "$OUT/calm.txt" || true
  [ "$idle" -ge 88 ] || echo 'THIS MAC NEVER BECAME CALM' | tee -a "$OUT/calm.txt"
fi
# What the shell of the user costs, as the engine asks it (crates/computer/src/login.rs). Three times each, in seconds.
if [ "$(uname -s)" != Darwin ] && ! win; then sh=bash; two='-l -i -c|-i -c'; elif mac; then sh=zsh; two='-l -i -c'; else sh=; two=; fi
if [ -n "$sh" ]; then
  { echo "SHELL is ${SHELL:-not set}"; TIMEFORMAT='%R s, processor %U + %S'; IFS='|'; for how in $two; do IFS=' '; for i in 1 2 3; do echo "$sh $how:"; time $sh $how true < /dev/null > /dev/null 2>&1; done; done; unset IFS; } > "$OUT/shell.txt" 2>&1 || true
fi
# ---------- The parts, one after the other
cat > "$WORK/parts.sh" <<'PARTS'
end=0
if [ "$(uname -s)" = Linux ]; then openbox & sleep 1; fi
for one in ${1//,/ }; do
  rounds=1; case $one in *:*) rounds=${one#*:}; one=${one%%:*};; esac
  echo "=== $one, $rounds rounds, $(date)"
  $AWAKE node bench/speed.mjs "$one" "$rounds" "$2" "$3" 2>&1 | tee "$3/$one.txt"
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "PART $one FAILED"; end=1; }
  # Beside each other, with what differs in red below.
  if [ "$one" = looks ] || [ "$one" = still ]; then with=flat; [ "$one" = looks ] || with=still; for a in "$3"/windows/*-new.png; do
    b=${a%.png}-$with.png; [ -f "$b" ] || continue; to="$3/$(basename "${a%-new.png}")"
    echo "$(basename "$to"): $(compare -metric AE -fuzz 3% "$a" "$b" "$to-differs.png" 2>&1 || true) pixels differ by more than 3 %"
    convert "$a" "$b" +append "$to-both.png" || true
  done | tee "$3/$one-differ.txt"; fi
done
exit $end
PARTS
if mac; then AWAKE='caffeinate -dims' bash "$WORK/parts.sh" "$PARTS" "$WORK/programs" "$OUT"
elif win; then AWAKE='' bash "$WORK/parts.sh" "$PARTS" "$WORK/programs" "$OUT"
else
  XDG_RUNTIME_DIR=$(mktemp -d); export XDG_RUNTIME_DIR
  AWAKE='' xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$WORK/parts.sh" "$PARTS" "$WORK/programs" "$OUT"
fi
