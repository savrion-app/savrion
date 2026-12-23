#!/usr/bin/env bash
# Packs the folder that packaging/linux/package.py made into the four Linux downloads:
#   Savrion-linux-x64.AppImage   one file, runs on the system's own WebKitGTK 4.1 (not bundled)
#   savrion_<version>_amd64.deb  installs to /opt/savrion, with a menu entry and /usr/bin/savrion
#   Savrion-linux-x64.tar.gz     the same programs in a folder Savrion/, to unpack anywhere
#   savrion-<version>-1.x86_64.rpm  the files of the .deb, for Fedora and others with rpm
# and SHA256SUMS.txt for those four. Runs on Ubuntu or Debian (dpkg-deb, dpkg-shlibdeps, mksquashfs, rpmbuild).
# They need at least the C library of the system that built the programs, see linux-build.yml.
# Installs, starts and signs nothing.
#
#   bash packaging/linux/bundle.sh <folder from package.py> <version> <AppImage runtime> <empty out folder>
#
# <AppImage runtime> is the type2 runtime from github.com/AppImage/type2-runtime, already checked
# against its SHA-256 by the caller. It is only copied in front of the image, never run here.
# SOURCE_DATE_EPOCH (seconds) sets every file time, so the same inputs give the same bytes.
set -euo pipefail
umask 022

if [ "$#" -ne 4 ]; then
  echo "Use: bundle.sh <folder from package.py> <version> <AppImage runtime> <empty out folder>" >&2
  exit 2
fi
src=$1 version=$2 runtime=$3 out=$4
: "${SOURCE_DATE_EPOCH:?Set SOURCE_DATE_EPOCH, for example to the commit time}"
export SOURCE_DATE_EPOCH

stop() { echo "$1" >&2; exit 1; }
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || stop "Expected a three-part version, not $version"
[ "$(uname -s)" = Linux ] || stop "Pack on Linux, so the modes and owners are right."
if [ ! -d "$out" ] || [ -n "$(ls -A "$out")" ]; then stop "The out folder must exist and be empty."; fi
[ -s "$runtime" ] || stop "No AppImage runtime at $runtime"
for tool in dpkg-deb dpkg-shlibdeps mksquashfs unsquashfs rpmbuild rpm tar gzip sha256sum desktop-file-validate; do
  command -v "$tool" >/dev/null || stop "Missing $tool"
done

# Exactly what package.py makes. Its desktop entry names the build folder, so it stays behind.
expected='LICENSE.txt
THIRD_PARTY.md
dev.savrion.desktop
savrion
savrion-dictation
savrion-engine
savrion.png
third-party.txt'
[ "$(cd "$src" && LC_ALL=C ls -A)" = "$expected" ] || stop "Unexpected files in $src"
for name in $expected; do
  if [ -L "$src/$name" ] || [ ! -f "$src/$name" ]; then stop "$name is not a plain file"; fi
done
programs=(savrion savrion-engine savrion-dictation)
texts=(LICENSE.txt THIRD_PARTY.md third-party.txt)

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

entry() { # <Exec> : a desktop entry for the menu
  printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=Savrion' 'Comment=Work with coding agents' \
    "Exec=$1" 'Icon=dev.savrion' 'Terminal=false' 'Categories=Development;'
}

# Copies the programs and texts into a folder: programs 755, the rest 644.
fill() {
  mkdir -p "$1"
  for name in "${programs[@]}"; do install -m 755 "$src/$name" "$1/$name"; done
  for name in "${texts[@]}"; do install -m 644 "$src/$name" "$1/$name"; done
}

stamp() { find "$1" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +; }

# ---------- .tar.gz
fill "$work/tar/Savrion"
install -m 644 "$src/savrion.png" "$work/tar/Savrion/savrion.png"
install -m 755 "$here/menu.sh" "$work/tar/Savrion/add-to-menu"
stamp "$work/tar"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" --format=gnu \
  -C "$work/tar" -cf - Savrion | gzip -9 -n > "$out/Savrion-linux-x64.tar.gz"

# ---------- .deb
deb=$work/deb
fill "$deb/opt/savrion"
install -D -m 644 "$src/savrion.png" "$deb/usr/share/icons/hicolor/256x256/apps/dev.savrion.png"
mkdir -p "$deb/usr/share/applications" "$deb/usr/bin" "$deb/usr/share/doc/savrion" "$deb/DEBIAN"
entry /opt/savrion/savrion > "$deb/usr/share/applications/dev.savrion.desktop"
desktop-file-validate "$deb/usr/share/applications/dev.savrion.desktop"
ln -s /opt/savrion/savrion "$deb/usr/bin/savrion"
{
  echo 'Savrion is licensed under the Apache License 2.0, below.'
  echo 'The components it uses, and their licences, are in /opt/savrion/third-party.txt.'
  echo
  cat "$src/LICENSE.txt"
} > "$deb/usr/share/doc/savrion/copyright"
# The libraries the programs link, as package names of the system that built them.
mkdir -p "$work/shlibs/debian"
printf 'Source: savrion\n\nPackage: savrion\nArchitecture: amd64\n' > "$work/shlibs/debian/control"
depends=$(cd "$work/shlibs" && dpkg-shlibdeps -O "${programs[@]/#/$deb/opt/savrion/}" | sed -n 's/^shlibs:Depends=//p')
[ -n "$depends" ] || stop "dpkg-shlibdeps found no libraries"
size=$(du -sk --exclude=DEBIAN "$deb" | cut -f1)
cat > "$deb/DEBIAN/control" <<EOF
Package: savrion
Version: $version
Architecture: amd64
Maintainer: Savrion maintainers <84642759+Dandr1s@users.noreply.github.com>
Installed-Size: $size
Depends: $depends
Recommends: libayatana-appindicator3-1, git, libnotify-bin, curl, pkexec | policykit-1
Section: devel
Priority: optional
Homepage: https://github.com/savrion-app/savrion
Description: Desktop app that runs coding agents side by side
 Savrion runs coding agents such as Claude Code and Codex side by side,
 each in its own task. The agents themselves are installed separately.
 The tray icon needs an AppIndicator library (recommended).
EOF
stamp "$deb"
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/savrion_${version}_amd64.deb" >/dev/null

# ---------- .rpm, from the files of the .deb. It asks for the libraries by their own names, which rpm finds in the programs.
mkdir -p "$work/rpm/tree" "$work/rpm/top"
cp -a "$deb/opt" "$deb/usr" "$work/rpm/tree/"
rm -r "$work/rpm/tree/usr/share/doc"
cat > "$work/rpm/savrion.spec" <<EOF
Name: savrion
Version: $version
Release: 1
Summary: Desktop app that runs coding agents side by side
License: Apache-2.0
URL: https://github.com/savrion-app/savrion
AutoProv: no
Recommends: libayatana-appindicator-gtk3
Recommends: git
Recommends: curl
Recommends: libnotify
# The programs stay byte for byte those of the other downloads.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%global use_source_date_epoch_as_buildtime 1
%global clamp_mtime_to_source_date_epoch 1
%global _buildhost savrion

%description
Savrion runs coding agents such as Claude Code and Codex side by side,
each in its own task. The agents themselves are installed separately.
The tray icon needs an AppIndicator library (recommended).

%install
mkdir -p "%{buildroot}"
cp -a "$work/rpm/tree/." "%{buildroot}/"

%files
%defattr(-,root,root,-)
%dir /opt/savrion
/opt/savrion/savrion
/opt/savrion/savrion-engine
/opt/savrion/savrion-dictation
/opt/savrion/LICENSE.txt
/opt/savrion/THIRD_PARTY.md
/opt/savrion/third-party.txt
/usr/bin/savrion
/usr/share/applications/dev.savrion.desktop
/usr/share/icons/hicolor/256x256/apps/dev.savrion.png
EOF
rpmbuild -bb --quiet --target x86_64 --define "_topdir $work/rpm/top" "$work/rpm/savrion.spec"
rpm=$out/savrion-$version-1.x86_64.rpm
mv "$work/rpm/top/RPMS/x86_64/savrion-$version-1.x86_64.rpm" "$rpm"
rpm -qp --qf '[%{FILENAMES} %{FILEDIGESTS}\n]' "$rpm" > "$work/inside-rpm"
for name in "${programs[@]}"; do
  sum=$(sha256sum "$src/$name" | cut -d' ' -f1)
  grep -Fqx "/opt/savrion/$name $sum" "$work/inside-rpm" || stop "The .rpm has another $name"
done

# ---------- AppImage: the runtime, then a squashfs of the AppDir
app=$work/Savrion.AppDir
fill "$app/usr/lib/savrion"
install -m 755 "$here/AppRun" "$app/AppRun"
install -m 755 "$here/menu.sh" "$app/usr/lib/savrion/add-to-menu"
install -m 644 "$src/savrion.png" "$app/dev.savrion.png"
ln -s dev.savrion.png "$app/.DirIcon"
entry savrion > "$app/dev.savrion.desktop"
desktop-file-validate "$app/dev.savrion.desktop"
stamp "$app"
# mksquashfs takes its times from SOURCE_DATE_EPOCH, and refuses time options beside it.
mksquashfs "$app" "$work/image.squashfs" -root-owned -noappend -comp zstd -quiet -no-progress
unsquashfs -l "$work/image.squashfs" > "$work/inside"
for name in "${programs[@]}"; do
  grep -qx "squashfs-root/usr/lib/savrion/$name" "$work/inside" || stop "The AppImage has no $name"
done
image=$out/Savrion-linux-x64.AppImage
cat "$runtime" "$work/image.squashfs" > "$image"
chmod 755 "$image"
# The image starts right where the runtime ends.
cmp -s -i "$(stat -c %s "$runtime")":0 "$image" "$work/image.squashfs"

# ---------- sums
(cd "$out" && sha256sum Savrion-linux-x64.AppImage "savrion_${version}_amd64.deb" Savrion-linux-x64.tar.gz "savrion-$version-1.x86_64.rpm" > SHA256SUMS.txt)
(cd "$out" && sha256sum --check --strict SHA256SUMS.txt)
echo "Depends: $depends"
echo "The .rpm asks for:"
rpm -qp --requires "$rpm"
