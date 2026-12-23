#!/usr/bin/env bash
# The file list of a folder that stays in memory: is it right, and is it faster? From the top of the repository, on a computer
# of GitHub.
#   tests   what can go wrong with it, and everything else of these two crates that touches it
#   speed   old and new in turns, in one program. More words: how many files, such as 1000,20000
#   disk    a disk that is really full halfway a line. Only Linux
#   engine  that the engine lets go of it, and commands that wait for copies
set -euo pipefail
what="${1:?tests, speed, disk or engine}"
mkdir -p out
out="$PWD/out/filelist-round2-$what${2:+-$2}.txt"
{
  echo "commit $(git rev-parse HEAD)"
  uname -a
  git --version
  echo "processors: $(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-?}")"
} | tee "$out"
rustup toolchain install 1.97.0 --profile minimal --component clippy
export RUSTUP_TOOLCHAIN=1.97.0 CARGO_INCREMENTAL=0
if [ "$what" = speed ]; then
  cargo test --release --locked -p git --lib --no-run
  FILELIST_FILES="${2:-1000,20000,100000}" cargo test --release --locked -p git --lib -- \
    --ignored --nocapture --test-threads=1 --exact desk::book_speed::measures_the_file_list_old_and_new | tee -a "$out"
  grep -q '^test result: ok. 1 passed' "$out"
elif [ "$what" = disk ]; then
  small="$(mktemp -d)"
  sudo mount -t tmpfs -o size=1m,mode=777 tmpfs "$small"
  SAVRION_SMALL_DISK="$small" cargo test --locked -p git --lib -- --ignored --exact \
    desk::book_tests::a_disk_that_is_full_halfway_a_line 2>&1 | tee -a "$out"
  sudo umount "$small"
  grep -q '^test result: ok. 1 passed' "$out"
elif [ "$what" = engine ]; then
  cargo build --locked -p agents --examples 2>&1 | tail -3
  cargo test --locked -p engine --bins the_list_of_the_folder 2>&1 | tee -a "$out"
  grep -q '^test result: ok. 1 passed' "$out"
  cargo test --locked -p engine --bins task:: 2>&1 | tee -a "$out"
  cargo test --locked -p engine --test whole keeping 2>&1 | tee -a "$out"
else
  # One bad part doesn't hide the others.
  bad=0
  part() { echo "=== $*" | tee -a "$out"; "$@" 2>&1 | tee -a "$out" || bad=1; }
  part cargo clippy --locked -p git --all-targets -- -D warnings
  part cargo test --locked -p git --lib
  part cargo test --locked -p git --lib -- --ignored --nocapture --exact desk::book_tests::how_long_one_tick_is
  part cargo test --locked -p git --no-fail-fast --test desk --test desk_kept --test review_desk --test review_desk2 \
    --test names --test ready --test reach
  exit $bad
fi
