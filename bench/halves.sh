#!/usr/bin/env bash
# Looks for the commit that made something slower or heavier. On a machine of GitHub, from the top of the repository, with the programs of
# the new version in from/:
#   bash bench/halves.sh "<commit> <commit> ..." start:10,rest:3
# With - in place of the commits it takes those of another run, from from/built. Builds each commit in turn, and measures the released version, all of them and the new one in the same rounds.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
TOP=$PWD; EXE=; if [ "${RUNNER_OS:-}" = Windows ]; then EXE=.exe; TOP=$(cygpath -m "$TOP"); fi
if [ "$(uname -s)" = Linux ]; then sudo apt-get install --yes -qq --no-install-recommends libssl-dev libxdo-dev libayatana-appindicator3-dev > /dev/null
elif [ "$(uname -s)" = Darwin ]; then export MACOSX_DEPLOYMENT_TARGET=13.3; fi
names=; at="$TOP/../half"; commits=$1
if [ "$1" = - ]; then commits=; mkdir -p "$TOP/out"; cp -R from/built "$TOP/out/built"; chmod -R u+x "$TOP/out/built"; names=$(cd "$TOP/out/built" && ls -d c* | tr '\n' ' '); names=" ${names% }"; fi
mkdir -p "$TOP/out/built"
for commit in $commits; do
  v="c${commit:0:8}"; echo "=== $v, $(date)"
  git fetch -q --depth=1 origin "$commit"
  if [ -d "$at" ]; then git -C "$at" checkout -q --force "$commit"; else git worktree add -q --detach "$at" "$commit"; fi
  # Before 0.1.2 the page was drawn 9 times too large outside Windows, and then nothing of it can be compared. The same repair, only here.
  sed -i.bak -E "s/root\.style\.fontSize = s\.text === 13/root.style.fontSize = !navigator.userAgent.includes('Windows') ? \`\${s.text \/ 13}px\` : s.text === 13/" "$at/ui/src/theme.ts"; rm "$at/ui/src/theme.ts.bak"
  grep -n 'root.style.fontSize' "$at/ui/src/theme.ts"
  npm --prefix "$at/ui" ci --no-audit --no-fund > /dev/null; npm --prefix "$at/ui" run build > /dev/null
  (cd "$at" && CARGO_TARGET_DIR="$TOP/target" cargo build --release --locked -j 4 -p engine -p savrion --bins)
  mkdir "$TOP/out/built/$v"; cp "$TOP/target/release/savrion$EXE" "$TOP/target/release/savrion-engine$EXE" "$TOP/out/built/$v/"
  git -C "$at" log -1 --format='%H %s' | tee "$TOP/out/built/$v/commit.txt"; names="$names $v"
done
METER_BUILT=$names; METER_VERSIONS="old$(printf ',%s' $names),new"; [ -d from/programs ] || METER_VERSIONS=${METER_VERSIONS%,new}; export METER_BUILT METER_VERSIONS
bash bench/speed.sh "$2"
