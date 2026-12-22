#!/usr/bin/env bash
# Only for a test branch, never to merge: memory at rest, memory of each extra chat and the time to start, against the base. Run it from
# the top of the repository on one Windows machine, with the whole history there: bash bench/compare.sh
# Both versions are built here, each in a folder of its own, and measured in turns. Results: out/. ROUNDS=8 takes another number of rounds.
set -euo pipefail
BASE=91bb60de4; NEW=88d8c6753; TOP="$PWD"; OUT="$TOP/out"; WORK="${RUNNER_TEMP:-$TOP/..}/perchat"; mkdir -p "$OUT" "$WORK"
WORK=$(cygpath -m "$WORK"); OUT=$(cygpath -m "$OUT")
export CARGO_INCREMENTAL=0 E2E_OUT="$OUT/windows"
python -m pip install --quiet --disable-pip-version-check psutil==7.0.0
for n in before after; do
  [ $n = before ] && c=$BASE || c=$NEW
  git worktree add --detach "$WORK/$n" "$c"
  (cd "$WORK/$n" && npm --prefix ui ci --no-audit --no-fund && npm --prefix ui run build && CARGO_TARGET_DIR="$WORK/target-$n" cargo build --release --locked -j 4 -p engine -p savrion)
  mkdir -p "$WORK/bin-$n"; cp "$WORK/target-$n"/release/savrion{,-engine}.exe "$WORK/bin-$n/"
done
sha256sum "$WORK"/bin-*/*.exe | tee "$OUT/programs.txt"
node bench/perchat-turns.mjs "$WORK/bin-before" "$WORK/bin-after" "$OUT/perchat-ci" "${ROUNDS:-6}" 3 15 2>&1 | tee "$OUT/perchat.txt"
