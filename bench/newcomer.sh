#!/usr/bin/env bash
# Only for a test branch, never to merge. Run it from the top of the repository, on windows-2022 (on windows-2025 the web view never
# opens its debugging port), ubuntu-24.04 or a Mac. The page and Rust are ready before this.
#   bash bench/newcomer.sh [chapter ...]     image install nothing claude codex folders close; also: offline drops places
# It builds the real download of this system, then walks. Pictures and walk.md are in ./out.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub'; exit 1; }
mkdir -p out; SOURCE_DATE_EPOCH=$(git log -1 --format=%ct); export SOURCE_DATE_EPOCH
built() { "$@" 2>&1 | tee -a out/build.txt | grep -v '^ *Compiling' || { tail -40 out/build.txt; exit 1; }; }
case "$RUNNER_OS" in
Windows)
  OUT="$(cygpath -m "$PWD")/out"; T="$(cygpath -m "$RUNNER_TEMP")"
  python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 pillow
  # The NSIS of the release, with the same check as release.yml.
  curl -fsSL --retry 3 -o "$T/nsis.zip" https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip
  echo "ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8  $T/nsis.zip" | sha256sum --check --strict
  powershell -NoProfile -Command "Expand-Archive '$T/nsis.zip' '$T/nsis' -Force"
  MAKENSIS="$(cygpath -m "$(find "$T/nsis" -name makensis.exe | awk '{ print length, $0 }' | sort -n | head -1 | cut -d' ' -f2-)")"; export MAKENSIS
  built node packaging/build.mjs
  SETUP=$(ls target/packaging/Savrion-*-setup.exe); sha256sum "$SETUP" | tee out/setup.txt
  # A person has a larger screen than the runner. When this doesn't work the walk makes do.
  powershell -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force' || true
  node bench/newcomer.mjs "$SETUP" "$OUT" "$@" ;;
Linux)
  OUT="$PWD/out"; W=$(mktemp -d "$RUNNER_TEMP/pack.XXXXXXXX"); mkdir "$W/out"
  sudo apt-get update -qq
  sudo apt-get install --yes --no-install-recommends libssl-dev libxdo-dev libayatana-appindicator3-dev cmake desktop-file-utils dpkg-dev squashfs-tools zstd rpm \
    webkit2gtk-driver xvfb xauth openbox xdotool imagemagick dbus x11-utils libegl1 libgl1 libgles2 libgl1-mesa-dri libegl-mesa0 fonts-dejavu-core librsvg2-common libayatana-appindicator3-1 libxdo3 > "$W/apt.txt"
  built cargo build --release --locked -j 4 -p engine -p savrion
  built node packaging/speech.mjs build
  cargo metadata --offline --locked --format-version 1 --features dictation/speech --filter-platform x86_64-unknown-linux-gnu > "$W/metadata.json"
  python3 -I -B -S packaging/linux/package.py target/release "$W/metadata.json" "$W/Savrion"
  curl -fsSL --retry 3 -o "$W/runtime" https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
  echo "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  $W/runtime" | sha256sum --check --strict
  VERSION=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
  built bash packaging/linux/bundle.sh "$W/Savrion" "$VERSION" "$W/runtime" "$W/out"
  export SAVRION_IMAGE="$W/out/Savrion-linux-x64.AppImage"; NODE=$(command -v node)
  XDG_RUNTIME_DIR=$(mktemp -d); export XDG_RUNTIME_DIR LANG=C.UTF-8
  printf 'openbox &\nexec "%s" bench/newcomer.mjs "$@"\n' "$NODE" > "$W/session.sh"
  xvfb-run --auto-servernum --server-args='-screen 0 1600x1000x24' dbus-run-session -- bash "$W/session.sh" "$W/out/savrion_${VERSION}_amd64.deb" "$OUT" "$@" ;;
macOS)
  OUT="$PWD/out"; W=$(mktemp -d "$RUNNER_TEMP/pack.XXXXXXXX"); mkdir "$W/app" "$W/out"; export MACOSX_DEPLOYMENT_TARGET=13.3
  if [ "$(uname -m)" = arm64 ]; then ARCH=arm64 TRIPLE=aarch64-apple-darwin; else ARCH=x64 TRIPLE=x86_64-apple-darwin; fi
  built cargo build --release --locked -j 4 -p engine -p savrion --target "$TRIPLE"
  built node packaging/speech.mjs build --target "$TRIPLE"
  built node packaging/mac/bundle.mjs build --reviewed --applications --with "target/$TRIPLE/release" --out "$W/app/Savrion.app"
  built bash packaging/mac/package.sh "$W/app/Savrion.app" "$ARCH" "$W/out"
  clang -Wall -Wextra -Wno-unused-parameter -fobjc-arc -dynamiclib -framework WebKit -framework AppKit -o "$W/drive.dylib" ui/test/window/mac-drive.m
  export SAVRION_DRIVE_LIBRARY="$W/drive.dylib"
  # Out of its app the signature names files that aren't there, so the pretend chapter takes these.
  export SAVRION_PLAIN="$PWD/target/$TRIPLE/release"
  # Short, because a socket has a name of at most 104 letters there.
  RUNNER_TEMP=$(mktemp -d /private/tmp/sav.XXXXXXXX); export RUNNER_TEMP
  node bench/newcomer.mjs "$W/out/Savrion-macos-$ARCH.dmg" "$OUT" "$@" ;;
esac
