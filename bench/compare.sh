#!/usr/bin/env bash
# Only for a test branch, never to merge: is the first word of a new task sooner than at the base? Run it from the top of the
# repository, with the whole history there. Both are built on this machine, each in a folder of its own, and measured in turns.
set -euo pipefail
BASE=f08fb76b; NEW=8e8d158f6; TOP="$PWD"; OUT="$TOP/out"; WORK="${RUNNER_TEMP:-$TOP/..}/firstword"; mkdir -p "$OUT" "$WORK"
export CARGO_INCREMENTAL=0 E2E_OUT="$OUT/windows"
for n in before after; do
  [ $n = before ] && c=$BASE || c=$NEW
  git worktree add --detach "$WORK/$n" "$c"
  (cd "$WORK/$n" && npm --prefix ui ci --no-audit --no-fund && npm --prefix ui run build && CARGO_TARGET_DIR="$WORK/target-$n" cargo build --release --locked -j 4 -p engine -p savrion)
  mkdir -p "$WORK/bin-$n"; cp "$WORK/target-$n"/release/savrion{,-engine}.exe "$WORK/bin-$n/"
done
sha256sum "$WORK"/bin-*/*.exe | tee "$OUT/programs.txt"
python -m pip install --quiet psutil
end=0
# cold: a pretend ACP agent, a real process that never starts ahead. claude: "Claude Code" played inside the engine, which needs 400 ms
# to load and may start ahead. It is not the real Claude Code.
# Many rounds of few tasks: the first one in a fresh folder is the question now.
node bench/firstword-turns.mjs "$WORK/bin-before" "$WORK/bin-after" "$OUT/firstword-ci2" cold 16 2 2>&1 | tee "$OUT/cold.txt" || end=1
node bench/firstword-turns.mjs "$WORK/bin-before" "$WORK/bin-after" "$OUT/firstword-ci2" claude 10 2 2>&1 | tee "$OUT/claude.txt" || end=1
node bench/firstword-stats.mjs "$OUT/firstword-ci2" | tee "$OUT/numbers.txt"
exit $end
