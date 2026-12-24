#!/usr/bin/env bash
# The file list of a folder that stays in memory: is it right, and is it faster? From the top of the repository, on a computer
# of GitHub.
#   tests   what can go wrong with it, and everything else of these two crates that touches it
#   speed   old and new in turns, in one program. More words: how many files, such as 1000,20000
#   disk    a disk that is really full halfway a line. Only Linux
#   engine  that the engine lets go of it, and commands that wait for copies
#   hang    the tests over and over, and what still runs when they don't end. Only Windows
set -euo pipefail
what="${1:?tests, speed, disk, engine or hang}"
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
elif [ "$what" = hang ]; then
  # Cargo itself says which test runs for over 60 seconds. The whole of it takes under five minutes on a good day.
  cargo test --locked -p git --no-run
  bad=0
  tries() { # tries <times> <what to test>
    for n in $(seq 1 "$1"); do
      echo "=== try $n: ${*:2}" | tee -a "$out"
      cargo test --locked -p git "${@:2}" >"out/try.txt" 2>&1 &
      pid=$!
      for _ in $(seq 1 96); do
        kill -0 $pid 2>/dev/null || break
        sleep 5
      done
      if kill -0 $pid 2>/dev/null; then
        echo "IT HANGS" | tee -a "$out"
        powershell -NoProfile -Command "Get-CimInstance Win32_Process | Where-Object { \$_.Name -match 'git|cargo|desk|names|ready|reach|sh.exe' } | Select-Object ProcessId, ParentProcessId, CreationDate, CommandLine | Format-List" | tee -a "$out"
        taskkill //F //T //IM cargo.exe >/dev/null 2>&1 || true
        bad=1
      fi
      wait $pid || bad=1
      grep -E "over 60 seconds|^test result|FAILED|panicked" out/try.txt | tee -a "$out" || true
      [ $bad = 0 ] || { cat out/try.txt | tail -150 | tee -a "$out"; return; }
    done
  }
  tries 4 --lib
  [ $bad = 1 ] || tries 2 --no-fail-fast --test desk --test desk_kept --test review_desk --test review_desk2 --test names --test ready --test reach
  exit $bad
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
