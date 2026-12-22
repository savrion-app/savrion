#!/bin/bash
# Ad-hoc signs an assembled Savrion.app, then packs it as a .dmg and a .tar.gz with their SHA-256.
# Runs on macOS only. Signs with no Apple certificate, no notarization and no hardened runtime.
# Uploads and publishes nothing.
#
#   bash packaging/mac/package.sh <path/to/Savrion.app> <arm64|x64> <empty output folder>
#
# Makes in the output folder:
#   Savrion-macos-<arch>.tar.gz   the app, for install.sh and the updater
#   Savrion-macos-<arch>.dmg      the app with an Applications link, for browser downloads
#   SHA256SUMS-<arch>.txt         "<sha256>  <file>" for both
#
# Signing order: the nested engine and speech program first, then the bundle (which signs the main program and seals
# Info.plist and Resources). No --deep for signing, as Apple advises; --deep is used only to verify.
# The app has no frameworks or other nested code. The script stops if it finds any.

set -euo pipefail

say() { printf 'package: %s\n' "$*"; }
fail() { printf 'package: error: %s\n' "$*" >&2; exit 1; }

[[ $# -eq 3 ]] || fail "use: package.sh <Savrion.app> <arm64|x64> <empty output folder>"
app=$1 arch=$2 out=$3
[[ $(uname -s) == Darwin ]] || fail "this runs on macOS only"
case $arch in
  arm64) slice=arm64 ;;
  x64) slice=x86_64 ;;
  *) fail "arch is arm64 or x64, not $arch" ;;
esac
[[ $(basename "$app") == Savrion.app && -d $app && ! -L $app ]] || fail "$app is not a Savrion.app folder"
[[ -d $out && ! -L $out ]] || fail "$out is not a folder"
[[ -z $(find "$out" -mindepth 1 -print -quit) ]] || fail "$out is not empty"
for tool in codesign spctl hdiutil ditto lipo shasum tar xattr plutil; do
  command -v "$tool" >/dev/null || fail "missing $tool"
done

app=$(cd "$app" && pwd -P)
out=$(cd "$out" && pwd -P)
macos=$app/Contents/MacOS
engine=$macos/savrion-engine
speech=$macos/savrion-dictation
main=$macos/savrion
name=Savrion-macos-$arch
work=$(mktemp -d "${TMPDIR:-/tmp}/savrion-package.XXXXXXXX")
mounted=""
cleanup() {
  # Detach only the image this script attached, by its own mount point.
  if [[ -n $mounted ]]; then hdiutil detach "$mounted" -quiet || hdiutil detach "$mounted" -force -quiet || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

# Only the three programs may hold code. Anything else would need its own signature first.
extra=$(find "$app/Contents" -mindepth 1 \( -name '*.framework' -o -name '*.dylib' -o -name '*.bundle' -o -name '*.app' -o -name '*.xpc' \) -print)
[[ -z $extra ]] || fail "unexpected nested code, sign it before the bundle: $extra"
[[ $(find "$macos" -mindepth 1 | sort) == "$main"$'\n'"$speech"$'\n'"$engine" ]] ||
  fail "Contents/MacOS must hold exactly savrion, savrion-dictation and savrion-engine"
for bin in "$main" "$engine" "$speech"; do
  lipo "$bin" -verify_arch "$slice" || fail "$(basename "$bin") is not built for $slice"
done
plutil -lint "$app/Contents/Info.plist" >/dev/null

say "signing ad-hoc ($arch), hardened runtime off"
# Leftover extended attributes make codesign refuse with "detritus not allowed".
xattr -cr "$app"
codesign --force --sign - --timestamp=none --identifier dev.savrion.desktop.engine "$engine"
codesign --force --sign - --timestamp=none --identifier dev.savrion.desktop.dictation "$speech"
codesign --force --sign - --timestamp=none "$app"

# Checks one signed app: valid, strict, ad-hoc and without the hardened runtime.
check_app() {
  local target=$1 where=$2 details
  codesign --verify --deep --strict --verbose=2 "$target" || fail "signature check failed ($where)"
  for bin in "$target/Contents/MacOS/"{savrion,savrion-engine,savrion-dictation} "$target"; do
    details=$(codesign --display --verbose=4 "$bin" 2>&1)
    grep -q '^Signature=adhoc$' <<<"$details" || fail "not ad-hoc signed: $bin ($where)"
    if grep -Eq '^CodeDirectory .*flags=.*runtime' <<<"$details"; then fail "hardened runtime is on: $bin ($where)"; fi
  done
  say "signature ok: $where"
}
check_app "$app" "the signed app"
codesign --display --verbose=2 "$app" 2>&1 | sed 's/^/  /'

# Gatekeeper is expected to reject an app that Apple has not notarized. Only logged, never a failure.
say "Gatekeeper assessment (a rejection is expected for an ad-hoc app):"
if spctl --assess --type execute -vv "$app" 2>&1 | sed 's/^/  /'; then
  say "note: spctl accepted the app. That is unusual for an ad-hoc build. Check the runner's settings."
fi

say "packing $name.tar.gz"
# COPYFILE_DISABLE keeps macOS tar from adding ._ files with extended attributes.
COPYFILE_DISABLE=1 tar -czf "$out/$name.tar.gz" -C "$(dirname "$app")" Savrion.app
mkdir "$work/tar"
tar -xzf "$out/$name.tar.gz" -C "$work/tar"
[[ $(find "$work/tar" -mindepth 1 -maxdepth 1) == "$work/tar/Savrion.app" ]] || fail "the archive holds more than Savrion.app"
check_app "$work/tar/Savrion.app" "unpacked from $name.tar.gz"

say "packing $name.dmg"
mkdir "$work/dmg"
ditto "$app" "$work/dmg/Savrion.app"
ln -s /Applications "$work/dmg/Applications"
# hdiutil on hosted runners sometimes fails with "Resource busy". Try a few times.
for attempt in 1 2 3 4 5; do
  if hdiutil create -quiet -volname Savrion -srcfolder "$work/dmg" -fs HFS+ -format UDZO \
    -imagekey zlib-level=9 -o "$out/$name.dmg"; then
    break
  fi
  rm -f "$out/$name.dmg"
  [[ $attempt -lt 5 ]] || fail "hdiutil create failed 5 times"
  say "hdiutil create failed, trying again in $((attempt * 5)) seconds"
  sleep $((attempt * 5))
done
hdiutil verify -quiet "$out/$name.dmg"
mkdir "$work/mount"
# -nobrowse and -noautoopen keep the image out of Finder: no window opens.
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$work/mount" "$out/$name.dmg"
mounted=$work/mount
check_app "$mounted/Savrion.app" "inside $name.dmg"
[[ -L $mounted/Applications ]] || fail "the image has no Applications link"
hdiutil detach "$mounted" -quiet
mounted=""

(cd "$out" && shasum -a 256 "$name.tar.gz" "$name.dmg") >"$out/SHA256SUMS-$arch.txt"
(cd "$out" && shasum -a 256 --check --strict "SHA256SUMS-$arch.txt")
say "done:"
ls -l "$out"
