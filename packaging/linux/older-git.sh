#!/bin/bash
# Tests Savrion with the Git that a Linux distribution ships, in a container of it. Only on a machine of GitHub.
#   bash packaging/linux/older-git.sh [ubuntu:24.04 | ubuntu:22.04 | debian:12]
# Three containers of one image: "own" has the distribution's Git with its updates, "new" a much newer one (the PPA of Git, or
# the one of Debian 13), and "first" the Git from before the security update of May 2024, which Debian doesn't have
# anymore. What fails in "own" and not in "new" is about the Git.
# Results in ./out/older-git: a log of each part, and SUMMARY.txt.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
cd "$(dirname "$0")/../.."
image=${1:-ubuntu:24.04}
case "$image" in
  ubuntu:24.04) first=1:2.43.0-1ubuntu7 more=software-properties-common ;;
  ubuntu:22.04) first=1:2.34.1-1ubuntu1 more=software-properties-common ;;
  debian:12) first='' more='' ;;
  *) echo "Savrion doesn't work with the Git of $image yet." >&2; exit 1 ;;
esac
containers='own new'; [ -z "$first" ] || containers="$containers first"
top=$PWD; out=$top/out/older-git; mkdir -p "$out"
work=$(mktemp -d "$RUNNER_TEMP/older-git.XXXXXXXX")
cargo=${CARGO_HOME:-$HOME/.cargo}; rustup=${RUSTUP_HOME:-$HOME/.rustup}
node=$(dirname "$(dirname "$(readlink -f "$(command -v node)")")")

# What the tests need besides Git is the same in all three.
cat > "$work/Dockerfile" <<'DOCKER'
ARG IMAGE
FROM $IMAGE AS base
ARG MORE
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install --yes --no-install-recommends \
  build-essential ca-certificates curl file libssl-dev pkg-config procps python3 $MORE unzip xz-utils zip
ARG ID
RUN useradd --create-home --uid "$ID" tester

FROM base AS own
RUN apt-get update && apt-get install --yes --no-install-recommends git

FROM base AS new
RUN if grep -q '^ID=debian' /etc/os-release; then \
    echo 'deb http://deb.debian.org/debian trixie main' > /etc/apt/sources.list.d/trixie.list && \
    apt-get update && apt-get install --yes --no-install-recommends --target-release trixie git; \
  else add-apt-repository --yes ppa:git-core/ppa && apt-get update && apt-get install --yes --no-install-recommends git; fi

FROM base AS first
ARG FIRST
RUN apt-get update && apt-get install --yes --no-install-recommends "git=$FIRST" "git-man=$FIRST"
DOCKER
for which in $containers; do
  docker build --target "$which" --tag "older-git-$which" --build-arg "IMAGE=$image" --build-arg "ID=$(id -u)" \
    --build-arg "FIRST=$first" --build-arg "MORE=$more" "$work" > "$out/image-$which.log" 2>&1 || { tail -40 "$out/image-$which.log"; exit 1; }
done

# `inside <which> <log> <command>`: the same paths as outside, so that all three use one build.
inside() {
  local which=$1 log=$2; shift 2
  docker run --rm --init --user "$(id -u)" --volume "$top:$top" --volume "$cargo:$cargo" --volume "$rustup:$rustup:ro" \
    --volume "$node:$node:ro" --workdir "$top" --env HOME=/home/tester --env "CARGO_HOME=$cargo" \
    --env "RUSTUP_HOME=$rustup" --env "CARGO_TARGET_DIR=$top/target/older-git" --env CARGO_INCREMENTAL=0 --env LANG=C.UTF-8 \
    --env "PATH=$cargo/bin:$node/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin" \
    --env "SAVRION_SAME=$out/same-$which.txt" \
    "older-git-$which" bash -c "$*" > "$out/$log.log" 2>&1
}
crates='-p git -p agents -p engine'
bad=0; summary=$out/SUMMARY.txt; : > "$summary"
say() { echo "$*" | tee -a "$summary"; }

for which in $containers; do
  inside "$which" "version-$which" 'git --version; dpkg-query --show git'
  say "$which: $(tr '\n' ' ' < "$out/version-$which.log")"
done

inside own build "cargo build --locked $crates --examples --bins && cargo test --locked $crates --no-run" ||
  { tail -60 "$out/build.log"; say 'The build failed.'; exit 1; }

# The small ones first: without these the rest says nothing.
part() { # <which> <log> <what it is> <command>
  if inside "$1" "$2" "$4"; then say "good  $3"; else say "BAD   $3 ($2.log)"; bad=1; tail -40 "$out/$2.log"; fi
}
part own stays 'the Git of the distribution stays offline when asked' \
  'cargo test --locked -p git --lib run::tests && cargo test --locked -p git --test offline'
[ -z "$first" ] || part first refused 'the Git from before the update is refused, and says why' \
  'SAVRION_TEST_OLD_GIT=1 cargo test --locked -p git --lib run::tests'
part own marks 'the names at the marks of a clash' 'cargo test --locked -p git --lib oldmerge::'
for which in own new; do
  part "$which" "same-$which" "copies, merges, solving, branches and Undo ($which)" 'cargo test --locked -p git --test same'
done
if diff "$out/same-own.txt" "$out/same-new.txt" > "$out/same.diff"; then
  say "good  both Gits made the same bytes ($(wc -l < "$out/same-own.txt") lines compared)"
else
  say 'BAD   the Gits made other bytes (same.diff)'; bad=1; head -40 "$out/same.diff"
fi

# Everything, with both. One run after the other: some tests measure time.
for which in own new; do
  inside "$which" "all-$which" "cargo test --locked --no-fail-fast $crates" || true
  sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' "$out/all-$which.log" | sort -u > "$out/failed-$which.txt"
  say "$which: $(awk '/^test result:/ { good += $4; bad += $6 } END { print good + 0, "tests passed,", bad + 0, "failed" }' "$out/all-$which.log")"
  # A test program that stops halfway has no list of its failures.
  awk '/^test result:/ { n++ } END { exit n < 3 }' "$out/all-$which.log" || { say "BAD   the tests with $which didn't run"; bad=1; }
done
comm -23 "$out/failed-own.txt" "$out/failed-new.txt" > "$out/only-own.txt"
if [ -s "$out/only-own.txt" ]; then
  say 'BAD   these fail only with the Git of the distribution:'; tee -a "$summary" < "$out/only-own.txt"; bad=1
else
  say 'good  no test fails only with the Git of the distribution'
fi
say "these fail with both, so that isn't about Git: $(comm -12 "$out/failed-own.txt" "$out/failed-new.txt" | tr '\n' ' ')"

# The other way around: without the question to Git, the traps in the tests do catch the Git from before the update.
[ -n "$first" ] || exit "$bad"
file=crates/git/src/run.rs
sed -i 's/if version < (2, 45) && !stays_offline/if version < (2, 45) \&\& false \&\& !stays_offline/' "$file"
if git diff --quiet -- "$file"; then say 'BAD   the question to Git has another form now: change this script'; exit 1; fi
if ! inside first without 'cargo test --locked --no-fail-fast -p git --test offline' && grep -q 'the program ran' "$out/without.log"; then
  say 'good  without the question, the Git from before the update starts the program of the folder'
else
  say 'BAD   the traps caught nothing (without.log)'; bad=1; tail -40 "$out/without.log"
fi
git checkout -- "$file"
exit "$bad"
