#!/usr/bin/env bash
# Only for a test branch, never to merge. Run it from the top of the repository on windows-2025 (or windows-2022):
#   bash bench/toolsearch.sh safety    does an @path bring anything without a question? Three versions of Claude Code
#   bash bench/toolsearch.sh sizes     what each request holds, with 0, 1 and 5 made-up tool servers
#   bash bench/toolsearch.sh rest      a late server, other things that come in by themselves, and what Claude Code asks itself
#   bash bench/toolsearch.sh second    after the first round: hostile settings of the user, what the model is told about where it
#                                      works, who brings the tools for web pages, our own page tool, and Plan first
#   bash bench/toolsearch.sh plan      how Plan first goes in three versions
# The real Claude Code, not signed in, with a made-up key, talks to a pretend API on this machine. Nothing is paid.
# What it finds is in ./out: `rows.txt` in short, and a JSON for each case.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub'; exit 1; }
unset ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN CLAUDE_CODE_OAUTH_TOKEN || true
OUT="$PWD/out"; mkdir -p "$OUT"; export CARGO_INCREMENTAL=0
NEWEST=2.1.356; FIRST=2.1.299; BEFORE=2.1.296
cargo test -p agents --locked --no-run
try() { # version, test, ways
  npm install --global --no-audit --no-fund "@anthropic-ai/claude-code@$1" >/dev/null
  echo "=== Claude Code $(claude --version) $2 $3" | tee -a "$OUT/rows.txt"
  SAVRION_OUT="$(cygpath -m "$OUT")/$1" ONLY="$3" cargo test -p agents --locked --lib "real_tests::search::$2" -- \
    --ignored --exact --test-threads=1 --nocapture > "$OUT/$1-$2.txt" 2>&1 || echo "FAILED $1 $2" | tee -a "$OUT/rows.txt"
  grep -E '^(ROW|FAILED|test |error)' "$OUT/$1-$2.txt" | tee -a "$OUT/rows.txt" || true
}
case "${1:-}" in
safety)
  try $NEWEST safety ''
  try $FIRST safety old,new,bare,open
  try $BEFORE safety old,new,bare,open ;;
sizes) try $NEWEST sizes '' ;;
rest)
  try $NEWEST beside ''
  try $NEWEST late ''
  try $NEWEST own '' ;;
second)
  try $NEWEST safety old,new,bare,open
  try $FIRST safety old,new,bare,open
  try $NEWEST name ''
  try $FIRST name ''
  try $NEWEST plan '' ;;
plan) for v in $NEWEST $FIRST $BEFORE; do try $v plan ''; done ;;
*) echo 'safety, sizes, rest, second or plan'; exit 2 ;;
esac
! grep -q '^FAILED' "$OUT/rows.txt"
