#!/usr/bin/env bash
# Installs the Linux downloads in a clean container and starts each on a virtual screen, with the pretend agent.
# Leaves a picture of every window. linux-build.yml runs it in the systems that Savrion promises to work on.
#   bash packaging/linux/test-start.sh <folder with the downloads> <out folder>
# Only as root in a container that is thrown away: it installs packages and adds a user.
set -euo pipefail
from=$(readlink -f "$1") out=$(readlink -f "$2")
[ -e /.dockerenv ] || { echo 'Only in a container.' >&2; exit 1; }
# shellcheck disable=SC1091 # what this system is
. /etc/os-release
echo "== $PRETTY_NAME, $(ldd --version 2>&1 | head -1)"

if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install --yes --no-install-recommends "$from"/savrion_*_amd64.deb
  test "$(readlink -f /usr/bin/savrion)" = /opt/savrion/savrion
  apt-get install --yes --no-install-recommends xvfb xauth imagemagick dbus procps desktop-file-utils fonts-dejavu-core \
    libegl1 libgl1 libgles2 libgl1-mesa-dri
else
  dnf install --assumeyes "$from"/savrion-*.x86_64.rpm
  rpm --verify savrion
  dnf install --assumeyes xorg-x11-server-Xvfb xorg-x11-xauth ImageMagick dbus-daemon procps-ng desktop-file-utils dejavu-sans-fonts util-linux tar gzip
fi
desktop-file-validate /usr/share/applications/dev.savrion.desktop
useradd --create-home tester
mkdir -p "$out"; chmod 777 "$out"
install -m 755 "$from/Savrion-linux-x64.AppImage" /home/tester/
tar -xzf "$from/Savrion-linux-x64.tar.gz" -C /home/tester
chown -R tester /home/tester

cat > /home/tester/start.sh <<'START'
set -euo pipefail
name=$1 out=$2; shift 2
top=$(mktemp -d /tmp/sav.XXXXXX)
mkdir -m 700 "$top/data" "$top/run"
# 0,0 is on the virtual screen. SAVRION_DATA keeps it apart from any other Savrion.
export SAVRION_DATA=$top/data SAVRION_POS=0,0 XDG_RUNTIME_DIR=$top/run HOME=$top GIT_CONFIG_NOSYSTEM=1
# A container has no FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
"$@" --fake > "$out/$name.txt" 2>&1 &
app=$!
stop() { kill "$app" 2>/dev/null || true; pkill -u "$(id -u)" -x savrion-engine 2>/dev/null || true; wait "$app" 2>/dev/null || true; }
trap stop EXIT
colours=0
for _ in $(seq 60); do
  sleep 1
  kill -0 "$app" 2>/dev/null || { echo "$name ended by itself"; cat "$out/$name.txt"; exit 1; }
  [ -S "$SAVRION_DATA/engine.sock" ] || continue
  import -window root "$out/$name.png"
  # An empty page has a few colours. The page with its letters and icons has hundreds.
  colours=$(identify -format %k "$out/$name.png")
  if [ "$colours" -gt 200 ]; then
    # The first picture can be half a page.
    sleep 5; import -window root "$out/$name.png"
    echo "ok   $name: the engine runs and the page is drawn ($(identify -format '%k colours' "$out/$name.png"))"; exit 0
  fi
done
echo "$name drew nothing in a minute ($colours colours)"; cat "$out/$name.txt"; exit 1
START

failed=0
try() { # <name> <program>
  runuser -u tester -- xvfb-run --auto-servernum --server-args='-screen 0 1280x800x24' \
    dbus-run-session -- bash /home/tester/start.sh "$1-$ID-$VERSION_ID" "$out" "$2" || failed=1
}
try package /usr/bin/savrion
try appimage /home/tester/Savrion-linux-x64.AppImage
try folder /home/tester/Savrion/savrion

runuser -u tester -- env HOME=/home/tester bash /home/tester/Savrion/add-to-menu
desktop-file-validate /home/tester/.local/share/applications/dev.savrion.desktop
exit "$failed"
