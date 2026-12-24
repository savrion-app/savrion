#!/usr/bin/env bash
# Only for a test branch, never to merge. Run it from the top of the repository on windows-2025, with the whole history there.
#   bash bench/planfirst.sh old   with chat.rs from before the second repair: the tests of an old plan file have to FAIL
#   bash bench/planfirst.sh new   with the repair: everything has to pass, in five versions of Claude Code
#   bash bench/planfirst.sh rest  the engine and the window: format, clippy, unit tests, and the clicks in a hidden Edge
# The real Claude Code, not signed in, with a made-up key, talks to a pretend API on this machine. Nothing is paid.
# It only ends well when each result is the one that is expected. Results: ./out/rows.txt
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub'; exit 1; }
unset ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN CLAUDE_CODE_OAUTH_TOKEN || true
BEFORE=${BEFORE:-2e653500}; OUT="$PWD/out"; mkdir -p "$OUT"; export CARGO_INCREMENTAL=0; end=0
say() { echo "$*" | tee -a "$OUT/rows.txt"; }
install() { npm install --global --no-audit --no-fund "@anthropic-ai/claude-code@$1" >/dev/null; say "=== $(claude --version)"; }
# what is expected (either: only its rows count), a name, a command
want() {
  local hope=$1 name=$2 got=pass; shift 2
  "$@" > "$OUT/$name.txt" 2>&1 || got=fail
  # A test that didn't run proves nothing.
  if [[ $name == real-* || $name == unit-* ]] && ! grep -q '^running 1 test' "$OUT/$name.txt"; then got=nothing; fi
  grep -E '^ROW' "$OUT/$name.txt" | tee -a "$OUT/rows.txt" || true
  if [ $got = "$hope" ] || { [ "$hope" = either ] && [ $got != nothing ]; }; then say "ok        $name: $got"; else say "NOT RIGHT $name: $got, expected $hope"; tail -40 "$OUT/$name.txt"; end=1; fi
}
real() { cargo test -p agents --locked --lib "real_tests::plan::$1" -- --ignored --exact --test-threads=1 --nocapture; }
unit() { cargo test -p agents --locked --lib "$1"; }
SEEN='seen_with_a_line_beside_it seen_before_the_start_and_after_a_change seen_when_it_was_only_in_the_input asked_for_again_when_there_is_none known_after_a_restart'
FAILS='old_file_and_the_new_plan_is_an_answer old_file_that_is_never_written_again old_file_and_savrion_is_new old_file_and_the_new_plan_is_in_the_input'
OLD="$FAILS old_file_that_is_written_again_at_once old_file_that_is_still_the_plan old_file_and_a_few_words new_file_and_a_few_words_in_the_input old_file_and_an_answer_in_one_piece an_explanation_never_replaces_the_plan"
# What Claude Code says about ExitPlanMode, word for word: does it put its file in there, and does it name it.
raw() { sed -i 's|^    pub fn line(&mut self, line: &str) {$|&\n        if line.contains("ExitPlanMode") \&\& (line.contains("tool_input") \|\| line.contains("can_use_tool") \|\| line.contains("\\"type\\":\\"assistant\\"")) { println!("ROW raw {}", line.chars().take(1200).collect::<String>()); }|' crates/agents/src/chat.rs; grep -q 'ROW raw' crates/agents/src/chat.rs; }
case "${1:-}" in
old)
  git fetch --quiet --unshallow origin 2>/dev/null || true
  git checkout $BEFORE -- crates/agents/src/chat.rs
  for t in an_old_plan_file_never_hides_a_newer_plan only_words_after_the_last_visible_thing_are_the_plan a_short_new_plan_isnt_hidden_by_an_older_one a_message_in_between_doesnt_lose_the_plan; do want fail "unit-$t" unit "$t"; done
  raw
  for v in 2.1.356 2.1.352; do
    install $v
    for t in $FAILS; do want fail "real-$v-$t" real "$t"; done
    want pass "real-$v-at-once" real old_file_that_is_written_again_at_once
  done
  # Before any of this, with the note of 0.1.2, which asks for the plan in the input: the old plan shows there too.
  git checkout 60b580b9 -- crates/agents/src/chat.rs crates/agents/src/chat_tests.rs
  install 2.1.356; want fail real-first-input real old_file_and_the_new_plan_is_in_the_input ;;
red)
  git fetch --quiet --depth 1 origin d2dd056327185361669b905646cc2d5ae16a6ce1; git checkout d2dd056327185361669b905646cc2d5ae16a6ce1 -- crates/agents/src/chat.rs
  want fail unit-old unit an_old_plan_file_never_hides_a_newer_plan
  for v in 2.1.356 2.1.352; do
    install $v
    for t in an_explanation_never_replaces_the_plan old_file_that_is_never_written_again; do want fail "real-$v-$t" real "$t"; done
    want pass "real-$v-in-one-piece" real old_file_and_an_answer_in_one_piece
  done ;;
new)
  want pass format cargo fmt --all --check
  want pass clippy cargo clippy -p agents --all-targets --locked -- -D warnings
  want pass examples cargo build -p agents --examples --locked
  want pass agents cargo test -p agents --locked --lib
  for v in 2.1.356 2.1.352; do
    install $v
    for t in $OLD; do want pass "real-$v-$t" real "$t"; done
  done
  for v in 2.1.356 2.1.352 2.1.299 2.1.296 2.1.270; do
    install $v
    for t in $SEEN; do want pass "real-$v-$t" real "$t"; done
    want pass "real-$v-whole" cargo test -p agents --locked --lib real_tests::plan_first_reads_asks_and_then_starts -- --ignored --exact --test-threads=1 --nocapture
  done ;;
rest)
  want pass clippy cargo clippy -p engine --all-targets --locked -- -D warnings
  want pass examples cargo build -p agents --examples --locked
  want pass engine cargo test -p engine --locked --bins
  cd ui; export SHOTS="$OUT"
  want pass types npm run check
  want pass ui node --test test/unit.mjs
  want pass demo npm run demo
  want pass clicks node test/plan-click.mjs
  want pass chat node test/chat.mjs 'a plan' ;;
*) echo 'old, new or rest'; exit 2 ;;
esac
say "end $end"; exit $end
