#!/usr/bin/env bash
# Our copies are compared with their number before an Undo, and that is slow for a large file. Three ways: `now` (our own few
# lines, built small as all of Savrion), `speed` (the same lines, with the git crate built for speed) and `library` (sha1, this
# commit). From the top of the repository, on a computer of GitHub, after the interface is built.
#   speed   how long they take, in turns
#   size    the two programs of the installer, and both packed together as the installer does it (LZMA)
#   files   where the time goes when 1000 files go back
#   wait    ways to wait for the disk on Windows, also without the rights of an administrator
#   right   that the library gives the right numbers, and that the list of what we use is right
set -euo pipefail
what="${1:?speed, size, files, wait or right}"
mkdir -p out
out="$PWD/out/undolarge-$what.txt"
{
  echo "commit $(git rev-parse HEAD)"
  uname -a
  echo "processors: $(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-?}")"
} | tee "$out"
export CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=1.97.0
rustup toolchain install 1.97.0 --profile minimal --component clippy
here="$PWD" before=6dc6ceac9fc0f562ae535b802018a9218ed9ff63
fast=(--config profile.release.package.git.opt-level=3)
old() {
  git fetch --depth=1 origin "$before"
  git worktree add --detach ../savrion-now "$before"
  cp crates/git/src/desk/clock_tests.rs ../savrion-now/crates/git/src/desk/clock_tests.rs
}
case "$what" in
speed)
  old
  try() { # try <way> <words for cargo test>
    case "$1" in
    now) (cd ../savrion-now && CARGO_TARGET_DIR="$here/target/way-now" cargo test --release --locked -p git --lib "${@:2}") ;;
    speed) (cd ../savrion-now && CARGO_TARGET_DIR="$here/target/way-speed" cargo test --release --locked "${fast[@]}" -p git --lib "${@:2}") ;;
    library) CARGO_TARGET_DIR="$here/target/way-library" cargo test --release --locked -p git --lib "${@:2}" ;;
    esac
  }
  for way in now speed library; do try $way --no-run; done
  for turn in 1 2 3 4 5; do
    for way in now speed library; do
      echo "=== $turn $way" | tee -a "$out"
      try $way -- --ignored --nocapture --test-threads=1 desk::clock_tests::how_long_an_undo 2>&1 | tee -a "$out"
    done
  done
  [ "$(grep -c '^test result: ok. 2 passed' "$out")" = 15 ]
  ;;
size)
  old
  cp -r ui/dist ../savrion-now/ui/dist
  export CARGO_TARGET_DIR="$here/target"
  e=; [ -z "${WINDIR:-}" ] || e=.exe
  weigh() { # weigh <way>
    rm -rf out/both.7z
    7z a -t7z -m0=lzma -mx=9 -ms=on out/both.7z "./target/release/savrion$e" "./target/release/savrion-engine$e" >/dev/null
    echo "SIZE $1: savrion $(wc -c <"target/release/savrion$e"), engine $(wc -c <"target/release/savrion-engine$e"), packed $(wc -c <out/both.7z)" | tee -a "$out"
    rm -f out/both.7z
  }
  (cd ../savrion-now && cargo build --release --locked -p engine -p savrion)
  weigh now
  (cd ../savrion-now && cargo build --release --locked "${fast[@]}" -p engine -p savrion)
  weigh speed
  cargo build --release --locked -p engine -p savrion
  weigh library
  ;;
files)
  cargo test --release --locked -p git --lib -- --ignored --nocapture --test-threads=1 --exact \
    desk::clock_tests::where_the_time_of_an_undo_goes 2>&1 | tee -a "$out"
  grep -q '^test result: ok. 1 passed' "$out"
  ;;
wait)
  test=desk::clock_tests::ways_to_wait_for_the_disk
  cargo test --release --locked -p git --lib --no-run 2>&1 | tee out/build.txt
  exe="$(sed -n 's/.*(\(target.*git-[0-9a-f]*\.exe\)).*/\1/p' out/build.txt | tail -1)"
  [ -n "$exe" ]
  exe="$(cygpath -ua "$exe")"
  "$exe" --ignored --nocapture --exact "$test" 2>&1 | tee -a "$out"
  # The same as somebody without those rights. Windows starts it by itself, so wait for its last line.
  printf '@echo off\r\nwhoami /groups\r\n"%s" --ignored --nocapture --exact %s\r\necho OVER\r\n' "$(cygpath -wa "$exe")" "$test" >out/plain.cmd
  MSYS_NO_PATHCONV=1 runas /trustlevel:0x20000 "cmd /c $(cygpath -wa out/plain.cmd) > $(cygpath -wa out/plain.txt) 2>&1" 2>&1 | tee -a "$out" || true
  for _ in $(seq 1 120); do
    grep -q '^OVER' out/plain.txt 2>/dev/null && break
    sleep 2
  done
  echo "=== without the rights of an administrator" | tee -a "$out"
  grep -E 'S-1-5-32-544|Mandatory Label|MEASURED|test result|panicked|denied|possible' out/plain.txt | tee -a "$out" || echo "it did not run" | tee -a "$out"
  grep -q '^test result: ok. 1 passed' "$out"
  ;;
right)
  cargo clippy --locked -p git --all-targets -- -D warnings 2>&1 | tee -a "$out"
  cargo test --locked -p git --lib desk:: 2>&1 | tee -a "$out"
  node packaging/licences.mjs --check 2>&1 | tee -a "$out"
  ;;
esac
