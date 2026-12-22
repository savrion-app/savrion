#!/usr/bin/env bash
# What the file list of a folder costs now. Changes nothing. Run it from the top of the repository, on a computer of GitHub.
# The answer is in ./out: a table to read, and every single time behind RAW.
set -euo pipefail
mkdir -p out
out="$PWD/out/filelist-round1.txt"
{
  echo "commit $(git rev-parse HEAD)"
  uname -a
  git --version
  echo "processors: $(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-?}")"
  df -h . || true
} | tee "$out"
rustup toolchain install 1.97.0 --profile minimal
export RUSTUP_TOOLCHAIN=1.97.0 CARGO_INCREMENTAL=0
cargo test --release --locked -p git --lib --no-run
FILELIST_FILES="${1:-1000,20000,100000}" \
  cargo test --release --locked -p git --lib -- --ignored --nocapture --test-threads=1 measures_the_file_list | tee -a "$out"
grep -q '^test result: ok. 1 passed' "$out"
