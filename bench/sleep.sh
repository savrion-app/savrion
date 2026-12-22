#!/usr/bin/env bash
# Only for a test branch, never to merge. Run it from the top of the repository, with the whole history there.
#   bash bench/sleep.sh tests     the Rust checks and tests of what changed, on any system
#   bash bench/sleep.sh measure   old and new built and measured in turns, in the real window, only on windows-2022. ROUNDS=2
# What it finds is in ./out.
set -euo pipefail
TOP="$PWD"; OUT="$TOP/out"; mkdir -p "$OUT"; export CARGO_INCREMENTAL=0
case "${1:-}" in
tests)
  end=0
  run() { local name=$1; shift; echo "=== $name"; "$@" 2>&1 | tee "$OUT/$name.txt" || { echo "FAILED: $name" | tee -a "$OUT/failed.txt"; end=1; }; }
  # The engine doesn't need the window, so no page and no packages for a window either.
  run format cargo fmt --all --check
  run clippy cargo clippy -p engine -p agents --all-targets --locked -- -D warnings
  run examples cargo build -p engine -p agents -p github -p connect -p documents --examples --locked
  run sleeps cargo test -p engine --locked --bin savrion-engine sleeps
  run whole-sleeps cargo test -p engine --locked --test whole sleeps
  # Everything of the engine, because each task goes through what changed.
  run engine cargo test -p engine --locked --no-fail-fast
  exit $end ;;
measure)
  [ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub'; exit 1; }
  BASE=839e637e; NEW=$(git rev-parse HEAD); WORK="$(cygpath -m "$RUNNER_TEMP")/sleep"; OUT=$(cygpath -m "$OUT"); mkdir -p "$WORK"; export E2E_OUT="$OUT/windows"
  python -m pip install --quiet --disable-pip-version-check psutil==7.0.0 pillow
  git worktree add --detach "$WORK/src" "$BASE"
  for n in old new; do
    (cd "$WORK/src"
      if [ $n = new ]; then git checkout --force --detach "$NEW"; fi
      # Without this the engine plays Claude itself with --fake, and there is no process to end. The same line in both versions.
      f=crates/engine/src/own_agents.rs
      sed -i 's/^            _ if self\.fake => AgentKind::Fake,$/            AgentKind::Claude if std::env::var_os("SAVRION_FAKE_CLAUDE").is_some() => agent,\n&/' $f
      git diff --stat; grep -q SAVRION_FAKE_CLAUDE $f
      npm --prefix ui ci --no-audit --no-fund; npm --prefix ui run build
      CARGO_TARGET_DIR="$WORK/target" cargo build --release --locked -j 4 -p engine -p savrion)
    mkdir -p "$WORK/$n"; cp "$WORK"/target/release/savrion{,-engine}.exe "$WORK/$n/"
  done
  (cd "$WORK/src" && CARGO_TARGET_DIR="$WORK/target" cargo build --release --locked -p agents --example pretend-claude)
  mkdir -p "$WORK/path"; cp "$WORK/target/release/examples/pretend-claude.exe" "$WORK/path/claude.exe"
  sha256sum "$WORK"/{old,new,path}/*.exe | tee "$OUT/programs.txt"
  export PATH="$(cygpath -u "$WORK/path"):$PATH"
  node bench/sleep-turns.mjs "$WORK/old" "$WORK/new" "$OUT" "${ROUNDS:-2}" 2>&1 | tee "$OUT/sleep.txt" ;;
*) echo 'tests or measure'; exit 2 ;;
esac
