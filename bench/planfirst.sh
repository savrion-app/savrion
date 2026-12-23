#!/usr/bin/env bash
# Only for a test branch, never to merge. Run it from the top of the repository on windows-2025, with the whole history there.
#   bash bench/planfirst.sh old   without the repair: since which Claude Code a plan is lost, and the new tests have to FAIL
#   bash bench/planfirst.sh new   with the repair: everything has to pass, in four versions of Claude Code
# The real Claude Code, not signed in, with a made-up key, talks to a pretend API on this machine. Nothing is paid.
# It only ends well when each result is the one that is expected. Results: ./out/rows.txt
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub'; exit 1; }
unset ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN CLAUDE_CODE_OAUTH_TOKEN || true
BASE=60b580b9; OUT="$PWD/out"; mkdir -p "$OUT"; export CARGO_INCREMENTAL=0; end=0
say() { echo "$*" | tee -a "$OUT/rows.txt"; }
install() { npm install --global --no-audit --no-fund "@anthropic-ai/claude-code@$1" >/dev/null; say "=== $(claude --version)"; }
# what is expected, a name, a command
want() {
  local hope=$1 name=$2 got=pass; shift 2
  "$@" > "$OUT/$name.txt" 2>&1 || got=fail
  # A test that didn't run proves nothing.
  if [[ $name == real-* ]] && ! grep -q '^running 1 test' "$OUT/$name.txt"; then got=nothing; fi
  grep -E '^ROW' "$OUT/$name.txt" | tee -a "$OUT/rows.txt" || true
  if [ $got = "$hope" ]; then say "ok        $name: $got"; else say "NOT RIGHT $name: $got, expected $hope"; tail -40 "$OUT/$name.txt"; end=1; fi
}
real() { cargo test -p agents --locked --lib "real_tests::$1" -- --ignored --exact --test-threads=1 --nocapture; }
SEEN='seen_with_a_line_beside_it seen_before_the_start_and_after_a_change seen_when_it_was_only_in_the_input asked_for_again_when_there_is_none known_after_a_restart'
case "${1:-}" in
old)
  git fetch --quiet --unshallow origin 2>/dev/null || true
  git checkout $BASE -- crates/agents/src/chat.rs crates/agents/src/chat_tests.rs ui/src/rows.ts ui/src/answers.ts ui/src/question.tsx
  cargo test -p agents --locked --lib --no-run
  for v in 2.1.270 2.1.272 2.1.274 2.1.276 2.1.278 2.1.280 2.1.281 2.1.282 2.1.283 2.1.284 2.1.285; do
    install $v; want pass "real-$v-what" real plan::what_a_version_does
  done
  for v in 2.1.356 2.1.299 2.1.296; do
    install $v
    for t in seen_with_a_line_beside_it seen_before_the_start_and_after_a_change seen_when_it_was_only_in_the_input asked_for_again_when_there_is_none; do want fail "real-$v-$t" real "plan::$t"; done
  done
  (cd ui && want fail ui node --test test/unit.mjs); grep -q '^NOT RIGHT' "$OUT/rows.txt" && end=1 ;;
new)
  want pass format cargo fmt --all --check
  want pass clippy cargo clippy -p agents --all-targets --locked -- -D warnings
  want pass examples cargo build -p agents --examples --locked
  want pass agents cargo test -p agents --locked --lib
  for v in 2.1.356 2.1.299 2.1.296 2.1.270; do
    install $v
    for t in $SEEN; do want pass "real-$v-$t" real "plan::$t"; done
    want pass "real-$v-whole" real plan_first_reads_asks_and_then_starts
  done
  (cd ui && want pass types npx tsc && want pass ui node --test test/unit.mjs); grep -q '^NOT RIGHT' "$OUT/rows.txt" && end=1 ;;
*) echo 'old or new'; exit 2 ;;
esac
say "end $end"; exit $end
