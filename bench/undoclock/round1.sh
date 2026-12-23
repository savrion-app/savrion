#!/usr/bin/env bash
# Undo when a clock is wrong, an old time is put back or a copy is damaged. From the top of the repository, on a computer of
# GitHub.
#   red            the tests on the version without the repairs: ten have to fail. One of them has to
#                  show that what the user wrote is gone
#   red2           what a second reader found, on the version before those repairs: each of those tests has to fail
#   red3           the same for what that reader found next, with only those tests on the version before. The rules for an Undo that was
#                  cut off are tried on this version, by taking three of them out in turns: each has to be missed
#   model          that same test as it is, with how long it takes. It's in `tests` too
#   check          only if all of this and the engine compiles, without a word from clippy. First, and on one system
#   tests          the same tests with the repairs, and everything else of this crate that touches them
#   clock          sets the real clock back during a command. Only Linux
#   down           data that goes to 0.1.2 and back again
#   engine         the parts of the engine that use this. Only Linux
#   cost <commit>  a look with 20,000 files, that version and this one in turns
set -euo pipefail
what="${1:?check, red, red2, red3, model, tests, clock, down, engine or cost}"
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
red3)
  all=desk::crash_tests::an_undo_that_is_cut_off_anywhere_never_loses_a_text_or_stops_the_work
  before=46f78b569e816d7d49803b4f360c194ef7636437
  git fetch --depth=1 origin "$before"
  git worktree add --detach ../savrion-red3 "$before"
  cp crates/git/src/desk/clock_tests.rs ../savrion-red3/crates/git/src/desk/clock_tests.rs
  (cd ../savrion-red3 && cargo test --locked -p git --lib --no-run)
  (cd ../savrion-red3 && cargo test --locked -p git --lib desk::clock_tests::) 2>&1 | tee -a "$out" || true
  for t in a_damaged_copy_is_made_again_from_the_folder a_file_in_the_place_of_a_folder_never_stops_the_work \
    a_file_that_was_cut_off_comes_back_by_its_name a_new_file_that_an_undo_removed_is_over \
    $([ -z "${WINDIR:-}" ] && echo a_copy_that_may_not_be_read_stops_nothing || echo a_copy_that_is_locked_for_more_than_a_day_stops_nothing); do
    grep -q "^test desk::clock_tests::$t ... FAILED" "$out" || { echo "$t didn't fail" | tee -a "$out"; bad=1; }
  done
  file=crates/git/src/desk/undo.rs
  without() { # without <what has to be said> <sed>: this test fails with those words when that rule is gone
    sed -i.was "$2" "$file"
    if cmp -s "$file" "$file.was"; then echo "nothing was taken out: $2" | tee -a "$out"; bad=1; fi
    cargo test --locked -p git --lib --no-run
    cargo test --locked -p git --lib -- --exact "$all" >out/without.txt 2>&1 && bad=1
    mv "$file.was" "$file"
    touch "$file"
    echo "=== without: $2" | tee -a "$out"
    grep -m3 "$1" out/without.txt | tee -a "$out" || { echo "it didn't say: $1" | tee -a "$out"; bad=1; }
  }
  without 'stuck ' 's/^            if self.is_under_file(&one.path) {$/            if false {/'
  without 'only the folder has it' 's/^        self.heal(&paths);$/        let _ = paths;/'
  without 'only the store had it' 's/^            (turn, o.path.clone())$/            (turn * 0 + i32::from(o.after != Side::Gone), o.path.clone())/'
  ;;
model)
  part cargo test --locked -p git --lib desk::crash_tests:: -- --nocapture
  grep '^MEASURED' "$out"
  ;;
tests)
  part cargo clippy --locked -p git --all-targets -- -D warnings
  part cargo test --locked -p git --lib desk::clock_tests::
  part cargo test --locked -p git --lib desk::crash_tests:: -- --nocapture
  part cargo test --locked -p git --lib -- --skip desk::crash_tests::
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
  cp crates/git/tests/down.rs ../savrion-old/crates/git/tests/down.rs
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
  # Both are measured in the same way.
  cp crates/git/src/desk/clock_tests.rs ../savrion-without/crates/git/src/desk/clock_tests.rs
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
  [ "$(grep -c '^test result: ok. 4 passed' "$out")" = 6 ]
  ;;
esac
exit $bad
