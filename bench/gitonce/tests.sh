#!/usr/bin/env bash
# Does one Git for all changes give the same bytes as a Git per file? From the top of the repository, on a computer of GitHub.
# Two words: how many random projects, and the number of the first one.
set -euo pipefail
mkdir -p out
out="$PWD/out/gitonce-tests.txt"
{ echo "commit $(git rev-parse HEAD)"; uname -a; git --version; } | tee "$out"
rustup toolchain install 1.97.0 --profile minimal --component clippy
export RUSTUP_TOOLCHAIN=1.97.0 CARGO_INCREMENTAL=0
# One bad part doesn't hide the others.
bad=0
part() { echo "=== $*" | tee -a "$out"; "$@" 2>&1 | tee -a "$out" || bad=1; }
part cargo clippy --locked -p git --all-targets -- -D warnings
part env GITONCE_ROUNDS="${1:-60}" GITONCE_SEED="${2:-1}" cargo test --locked -p git --no-fail-fast --test diffs -- --nocapture
part cargo test --locked -p git --lib
part cargo test --locked -p git --no-fail-fast --test desk --test desk_kept --test review_desk --test review_desk2 \
  --test planted --test isolation --test again --test names
exit $bad
