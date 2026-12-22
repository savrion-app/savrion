#!/usr/bin/env bash
# Only for a test branch, never to merge: does Savrion use less of the processor than the base, at rest and while agents write? Run it from
# the top of the repository, with the whole history there. All are built on this machine, each from a folder of its own, and measured in turns.
# A hosted machine has no graphics card: there the processor also does what the graphics card does on a PC.
set -euo pipefail
BASE=${BASE:-722311589a11}; MINE=${MINE:-4a507f325af1}; NEW=${NEW:-5fb4029ca55b}; TOP="$PWD"; OUT="$TOP/out"; WORK="${RUNNER_TEMP:-$TOP/..}/quiet"; mkdir -p "$OUT" "$WORK"
export CARGO_INCREMENTAL=0 E2E_OUT="$OUT/windows"
python -c 'import psutil' 2>/dev/null || python -m pip install --disable-pip-version-check --quiet psutil
# old: the base. mine: the commits about the processor. new: those and the seven that make the first script smaller, so their part in the start shows.
for n in old mine new; do
  case $n in old) c=$BASE;; mine) c=$MINE;; new) c=$NEW;; esac
  git worktree add --detach "$WORK/$n" "$c"
  (cd "$WORK/$n" && npm --prefix ui ci --no-audit --no-fund && npm --prefix ui run build && CARGO_TARGET_DIR="$WORK/target" cargo build --release --locked -j 4 -p engine -p savrion)
  mkdir -p "$WORK/bin-$n"; cp "$WORK/target"/release/savrion{,-engine}.exe "$WORK/bin-$n/"
done
{ echo "old $BASE, mine $MINE, new $NEW"; sha256sum "$WORK"/bin-*/*.exe; } | tee "$OUT/programs.txt"
[ "$(sha256sum "$WORK"/bin-*/savrion.exe | cut -d" " -f1 | sort -u | wc -l)" = 3 ] || { echo "two of the programs are the same"; exit 1; }
end=0
# what, seconds measured in each window, windows of each. "rest" begins after the first minute.
for x in "start 0 12" "five 45 6" "one 45 5" "busy 30 5" "rest 90 4"; do
  [ "${x%% *}" = start ] && more=("mine=$WORK/bin-mine") || more=()
  node bench/quiet-turns.mjs "$OUT/quiet" $x "old=$WORK/bin-old" "${more[@]}" "new=$WORK/bin-new" 2>&1 | tee "$OUT/${x%% *}.txt" || end=1
done
cat "$OUT"/quiet/*.md | tee "$OUT/quiet.md"; [ -z "${GITHUB_STEP_SUMMARY:-}" ] || cat "$OUT/quiet.md" >> "$GITHUB_STEP_SUMMARY"
exit $end
