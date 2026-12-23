#!/usr/bin/env bash
# Undo when a clock is wrong, an old time is put back or a copy is damaged. From the top of the repository, on a computer of
# GitHub.
#   red            the tests on the version without the repairs: ten have to fail. One of them has to
#                  show that what the user wrote is gone
#   red2           what a second reader found, on the version before those repairs: each of those tests has to fail
#   check          only if all of this and the engine compiles, without a word from clippy. First, and on one system
#   tests          the same tests with the repairs, and everything else of this crate that touches them
#   clock          sets the real clock back during a command. Only Linux
#   down           data that goes to 0.1.2 and back again
#   engine         the parts of the engine that use this. Only Linux
#   cost <commit>  a look with 20,000 files, that version and this one in turns
set -euo pipefail
what="${1:?check, red, red2, tests, clock, down, engine or cost}"
mkdir -p out
out="$PWD/out/undoclock-$what.txt"
{
  echo "commit $(git rev-parse HEAD)"
  uname -a
  git --version
  echo "processors: $(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-?}")"
} | tee "$out"
export CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=1.97.0
rustup toolchain install 1.97.0 --profile minimal --component clippy
bad=0
# One bad part doesn't hide the others.
part() { echo "=== $*" | tee -a "$out"; "$@" 2>&1 | tee -a "$out" || bad=1; }
one() { # one <test>: exactly this one ran and is right
  part cargo test --locked -p git "${@:2}" -- --ignored --nocapture --exact "$1"
  tail -4 "$out" | grep -q '^test result: ok. 1 passed' || bad=1
}
case "$what" in
check)
  part cargo clippy --locked -p git -p engine --all-targets -- -D warnings
  ;;
red)
  cargo test --locked -p git --lib --no-run
  cargo test --locked -p git --lib desk::clock_tests:: 2>&1 | tee -a "$out" || true
  grep -q '^test result: FAILED. 1 passed; 10 failed' "$out"
  # Not only that it fails: the file has the text from before the user, and Undo said that this is right.
  grep -A2 'the words of the user are gone: Undo { back: \["file 1.txt"\]' "$out" | grep -qF 'left: "file 1\n"'
  grep -q '^test desk::clock_tests::a_file_that_is_only_touched_did_not_change ... ok' "$out"
  ;;
red2)
  cargo test --locked -p git --lib --no-run
  cargo test --locked -p git --lib desk::clock_tests:: 2>&1 | tee -a "$out" || true
  for t in a_copy_with_other_bytes_is_never_put_back a_cut_off_undo_keeps_the_last_good_text_of_an_edit \
    a_cut_off_undo_keeps_the_last_good_text_of_a_new_name a_file_of_lfs_that_is_only_touched_did_not_change \
    what_a_cut_off_undo_left_behind_is_said_until_somebody_sees_it \
    $([ -z "${WINDIR:-}" ] || echo a_copy_that_is_locked_for_a_moment_is_not_damaged); do
    grep -q "^test desk::clock_tests::$t ... FAILED" "$out" || { echo "$t didn't fail" | tee -a "$out"; bad=1; }
  done
  ;;
tests)
  part cargo clippy --locked -p git --all-targets -- -D warnings
  part cargo test --locked -p git --lib desk::clock_tests::
  part cargo test --locked -p git --lib
  part cargo test --locked -p git --no-fail-fast --test desk --test desk_kept --test review_desk --test review_desk2 \
    --test names --test ready --test reach
  ;;
clock)
  sudo timedatectl set-ntp false || true
  one desk::clock_tests::the_real_clock_goes_back_during_a_command --lib
  sudo timedatectl set-ntp true || true
  ;;
down)
  export SAVRION_DOWN="$PWD/out/down"
  mkdir -p "$SAVRION_DOWN"
  one make --test down
  git fetch --depth=1 origin tag v0.1.2
  git worktree add --detach ../savrion-old v0.1.2
  grep -v desk_awake crates/git/tests/down.rs >../savrion-old/crates/git/tests/down.rs
  cd ../savrion-old
  one older --test down
  cd - >/dev/null
  one newer --test down
  rm -rf "$SAVRION_DOWN"
  ;;
engine)
  part cargo build --locked -p agents --examples
  part cargo test --locked -p engine --bins task::
  part cargo test --locked -p engine --test whole keeping
  ;;
cost)
  old="${2:?the commit without the repairs}"
  git fetch --depth=1 origin "$old"
  git worktree add --detach ../savrion-without "$old"
  for turn in build 1 2 3; do
    for at in ../savrion-without "$PWD"; do
      echo "=== $turn $(basename "$at") $(git -C "$at" rev-parse --short HEAD)" | tee -a "$out"
      if [ "$turn" = build ]; then
        (cd "$at" && cargo test --release --locked -p git --lib --no-run)
      else
        (cd "$at" && cargo test --release --locked -p git --lib -- --ignored --nocapture --test-threads=1 \
          desk::clock_tests::how_long) 2>&1 | tee -a "$out"
      fi
    done
  done
  [ "$(grep -c '^test result: ok. 3 passed' "$out")" = 6 ]
  ;;
esac
exit $bad
