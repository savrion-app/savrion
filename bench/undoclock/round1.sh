#!/usr/bin/env bash
# Undo when the clock of the disk or of this computer is wrong. From the top of the repository, on a computer of GitHub.
#   tests   the tests of that, and everything else of this crate that touches it
#   clock   sets the real clock back during a command. Only Linux
#   down    data that goes to 0.1.2 and back again
#   engine  the parts of the engine that use this. Only Linux
set -euo pipefail
what="${1:?tests, clock, down or engine}"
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
esac
exit $bad
