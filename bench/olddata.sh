#!/usr/bin/env bash
# People from 0.1.1 and 0.1.2 lose nothing. Only for a machine of GitHub, from the top of the repository:
#   bash bench/olddata.sh <part,part> [0.1.1|0.1.2 ...]
# Parts of the engine: upgrade kills cutnew two full readonly powercut. Of the real window, on its own: window.
# Everything that was found stands in ./out.
set -uo pipefail
list=${1:?which part}; shift; [ $# -gt 0 ] || set -- 0.1.2 0.1.1
here=$PWD; mkdir -p out; export OLD_OUT="$here/out" OLD_PROGRAMS="$here/out-programs"
exe=; case "$(uname -s)" in MINGW*|MSYS*) exe=.exe; OLD_OUT=$(cygpath -m "$OLD_OUT"); OLD_PROGRAMS=$(cygpath -m "$OLD_PROGRAMS");; esac
if [ "$list" = window ]; then
  case "$(uname -s)" in
    Linux) sudo apt-get update -qq; sudo apt-get install --yes -qq --no-install-recommends libssl-dev libxdo-dev libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev \
      webkit2gtk-driver xvfb xauth openbox xdotool imagemagick dbus libegl1 libgl1 libgles2 libgl1-mesa-dri libegl-mesa0 fonts-dejavu-core libsecret-1-0 > /dev/null || exit 1;;
    # A socket has a name of at most 104 letters there, so the folder is a short one.
    Darwin) TMPDIR=$(mktemp -d /private/tmp/sav.XXXXXXXX); export TMPDIR SAVRION_DRIVE_LIBRARY="$TMPDIR/drive.dylib"
      clang -fobjc-arc -dynamiclib -framework WebKit -framework AppKit -o "$SAVRION_DRIVE_LIBRARY" ui/test/window/mac-drive.m || exit 1;;
    MINGW*|MSYS*) python -m pip install --quiet --disable-pip-version-check psutil Pillow || exit 1;;
  esac
fi
node bench/olddata/get.mjs || exit 1
# This version, with a number of its own: the released one is 0.1.2 too, and a window looks at the number of an engine.
node packaging/test-self-update.mjs number 0.1.1 0.1.2 || exit 1
[ -f ui/dist/index.html ] || (cd ui && npm run build) || exit 1
what="-p engine"; [ "$list" = window ] && what="-p engine -p savrion"
# Fewer rounds of making it small: the same code, and much sooner there.
CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo build --release $what || exit 1
mkdir -p "$OLD_PROGRAMS/new"; cp "target/release/savrion-engine$exe" "$OLD_PROGRAMS/new/"; [ "$list" = window ] && cp "target/release/savrion$exe" "$OLD_PROGRAMS/new/"

# A disk of its own, small enough to fill.
disk() {
  case "$(uname -s)" in
    Linux) export OLD_IMAGE=/var/tmp/savrion-old.img OLD_MOUNT=/mnt/savrion-old; truncate -s 700M $OLD_IMAGE; mkfs.ext4 -q -m 0 $OLD_IMAGE; sudo mkdir -p $OLD_MOUNT; sudo mount -o loop $OLD_IMAGE $OLD_MOUNT; sudo mkdir -p $OLD_MOUNT/t; sudo chown "$(id -u):$(id -g)" $OLD_MOUNT/t; chmod 700 $OLD_MOUNT/t; export OLD_TOP=$OLD_MOUNT/t OLD_SAVED=/var/tmp/savrion-old-saved;;
    Darwin) hdiutil create -quiet -size 700m -fs APFS -volname savrion-old /tmp/savrion-old.dmg; hdiutil attach -quiet -owners on /tmp/savrion-old.dmg; mkdir -m 700 /Volumes/savrion-old/t; export OLD_TOP=/Volumes/savrion-old/t OLD_SAVED=/private/tmp/savrion-old-saved;;
    *) printf 'create vdisk file="%s" maximum=700 type=expandable\nselect vdisk file="%s"\nattach vdisk\ncreate partition primary\nformat fs=ntfs label=old quick\nassign letter=V\n' "$(cygpath -w "$RUNNER_TEMP/old.vhdx")" "$(cygpath -w "$RUNNER_TEMP/old.vhdx")" > "$RUNNER_TEMP/disk.txt"; MSYS_NO_PATHCONV=1 diskpart /s "$(cygpath -w "$RUNNER_TEMP/disk.txt")" || return 1; mkdir -p /v/t; export OLD_TOP='V:\t' OLD_SAVED="$(cygpath -w "$RUNNER_TEMP")\\old-saved";;
  esac
}
bad=0
if [ "$list" = window ]; then
  for v in "$@"; do
    echo "== $v, window"; mkdir -p "out/$v"; export OLD_VERSION=$v SAVRION_OLD="$OLD_PROGRAMS/$v" E2E_OUT="$OLD_OUT/$v" E2E_KEEP=1
    if [ "$(uname -s)" = Linux ]; then
      XDG_RUNTIME_DIR=$(mktemp -d); export XDG_RUNTIME_DIR
      xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash -c 'openbox & node bench/olddata/window.mjs "$OLD_PROGRAMS/new"' 2>&1 | tee "out/window-$v.txt" || bad=1
    else node bench/olddata/window.mjs "$OLD_PROGRAMS/new" 2>&1 | tee "out/window-$v.txt" || bad=1; fi
  done
  exit $bad
fi
# Parts that need a disk of their own come last.
case ",$list," in *,full,*|*,powercut,*) own=1;; *) own=;; esac
for part in $(printf '%s' "$list" | tr ',' '\n' | awk '{ print ($0 ~ /^(full|powercut)$/), $0 }' | sort -s -k1,1n | cut -d' ' -f2); do
  case "$part" in full|powercut) [ -n "$own" ] && { disk || exit 1; own=; };; esac
  for v in "$@"; do echo "== $v, $part"; node bench/olddata/olddata.mjs "$v" "$part" 2>&1 | tee "out/$part-$v.txt" || bad=1; done
done
exit $bad
