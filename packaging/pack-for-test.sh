#!/bin/bash
# Builds and packs this checkout for a test of the update, as linux-build.yml and mac-build.yml do. Only on a machine of GitHub.
#   bash packaging/pack-for-test.sh <new folder> [<arch> <triple>]    the two only on a Mac
# Can be used twice in one job, for two versions.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
cd "$(dirname "$0")/.."
new=$1; mkdir "$new"
work=$(mktemp -d "$RUNNER_TEMP/savrion.XXXXXXXX")
# The page has the version inside too.
[ -d ui/node_modules ] || npm --prefix ui ci --no-audit --no-fund
npm --prefix ui run build
if [ "$(uname)" = Darwin ]; then
  arch=$2 triple=$3
  # The same lowest macOS as the downloads.
  MACOSX_DEPLOYMENT_TARGET=$(sed -n "s/^      MACOSX_DEPLOYMENT_TARGET: '\(.*\)'$/\1/p" .github/workflows/mac-build.yml)
  test -n "$MACOSX_DEPLOYMENT_TARGET"; export MACOSX_DEPLOYMENT_TARGET
  cargo build --release --locked -j 4 -p engine -p savrion --target "$triple"
  node packaging/speech.mjs build --target "$triple"
  node packaging/mac/bundle.mjs build --reviewed --applications --with "target/$triple/release" --out "$work/Savrion.app"
  bash packaging/mac/package.sh "$work/Savrion.app" "$arch" "$new"
  # Under the name that install.sh reads.
  cp "$new/SHA256SUMS-$arch.txt" "$new/SHA256SUMS.txt"
else
  cargo build --release --locked -j 4 -p engine -p savrion
  node packaging/speech.mjs build
  cargo metadata --offline --locked --format-version 1 --features dictation/speech \
    --filter-platform x86_64-unknown-linux-gnu > "$work/metadata.json"
  python3 -I -B -S packaging/linux/package.py target/release "$work/metadata.json" "$work/Savrion"
  url=$(sed -n 's/^  APPIMAGE_RUNTIME_URL: //p' .github/workflows/linux-build.yml)
  sum=$(sed -n 's/^  APPIMAGE_RUNTIME_SHA256: //p' .github/workflows/linux-build.yml)
  curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$work/runtime" "$url"
  echo "$sum  $work/runtime" | sha256sum --check --strict
  version=$(sed -n '/^\[workspace.package\]/,/^$/s/^version = "\(.*\)"/\1/p' Cargo.toml)
  SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) bash packaging/linux/bundle.sh "$work/Savrion" "$version" "$work/runtime" "$new"
  mv "$new/savrion_${version}_amd64.deb" "$new/Savrion-linux-x64.deb"
fi
