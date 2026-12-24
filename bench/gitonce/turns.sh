#!/usr/bin/env bash
# How long the changes of a chat take in the old and the new way, in turns. Changes nothing. Run it from the top of the
# repository, on a computer of GitHub. One word: how many changed files, such as 1,10,100
# The answer is in ./out: a table to read, and every single time behind RAW.
set -euo pipefail
files="${1:-1,10,100,500}"
mkdir -p out
out="$PWD/out/gitonce-turns-${files//,/-}.txt"
{
  echo "commit $(git rev-parse HEAD)"
  uname -a
  git --version
  echo "processors: $(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-?}")"
} | tee "$out"
rustup toolchain install 1.97.0 --profile minimal
export RUSTUP_TOOLCHAIN=1.97.0 CARGO_INCREMENTAL=0
cargo test --release --locked -p git --test diffs_speed --no-run
GITONCE_FILES="$files" cargo test --release --locked -p git --test diffs_speed -- \
  --ignored --nocapture --test-threads=1 --exact how_long_the_changes_take_old_and_new 2>&1 | tee -a "$out"
grep -q '^test result: ok. 1 passed' "$out"
