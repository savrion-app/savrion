#!/bin/bash
# Tests Savrion with the Git that a Linux distribution ships, in a container of it. Only on a machine of GitHub.
#   bash packaging/linux/older-git.sh [ubuntu:24.04 | ubuntu:22.04 | debian:12]
# Containers of one image: "own" has the distribution's Git with its updates, "new" a much newer one (the PPA of Git, or the
# one of Debian 13), "first" the Git from before the security update of May 2024, and "half" the official 2.45.0, which came
# just before that update.
# What fails in "own" and not in "new" is about the Git. "first" and "half" have to be refused.
# Results in ./out/older-git: a log of each part, and SUMMARY.txt.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
cd "$(dirname "$0")/../.."
image=${1:-ubuntu:24.04}
case "$image" in
  ubuntu:24.04) first=1:2.43.0-1ubuntu7 more=software-properties-common ;;
  ubuntu:22.04) first=1:2.34.1-1ubuntu1 more='gnupg software-properties-common' ;;
  # Debian doesn't have that one anymore, so it's built: the last official 2.39 without the update.
  debian:12) first=source:2.39.3:7aa19f7cd54df2edb9b66dd74c1acf9672ebfe1d018e0d88789450d31fdab7eb more='' ;;
  *) echo "Savrion doesn't work with the Git of $image yet." >&2; exit 1 ;;
esac
containers='own new half first'
top=$PWD; out=$top/out/older-git; mkdir -p "$out"
work=$(mktemp -d "$RUNNER_TEMP/older-git.XXXXXXXX")
cargo=${CARGO_HOME:-$HOME/.cargo}; rustup=${RUSTUP_HOME:-$HOME/.rustup}
node=$(dirname "$(dirname "$(readlink -f "$(command -v node)")")")

# An official Git: source:<version>:<sha256>.
cat > "$work/source.sh" <<'SOURCE'
set -euo pipefail
IFS=: read -r _ version sum <<< "$1"
apt-get update; apt-get install --yes --no-install-recommends zlib1g-dev; cd /tmp
curl -sSfLO --retry 6 --retry-all-errors "https://mirrors.edge.kernel.org/pub/software/scm/git/git-$version.tar.xz"
echo "$sum  git-$version.tar.xz" | sha256sum -c
tar xf "git-$version.tar.xz"
make -C "git-$version" -j4 prefix=/usr/local NO_GETTEXT=1 NO_TCLTK=1 NO_CURL=1 NO_EXPAT=1 all install
test "$(git --version)" = "git version $version"
SOURCE

# What the tests need besides Git is the same in all of them.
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
COPY source.sh /
RUN case "$FIRST" in \
  source:*) bash /source.sh "$FIRST" ;; \
  *) apt-get update && apt-get install --yes --no-install-recommends "git=$FIRST" "git-man=$FIRST" ;; esac

FROM base AS half
COPY source.sh /
RUN bash /source.sh source:2.45.0:0aac200bd06476e7df1ff026eb123c6827bc10fe69d2823b4bf2ebebe5953429
DOCKER
for which in $containers; do
  docker build --target "$which" --tag "older-git-$which" --build-arg "IMAGE=$image" --build-arg "ID=$(id -u)" \
    --build-arg "FIRST=$first" --build-arg "MORE=$more" "$work" > "$out/image-$which.log" 2>&1 ||
    { tail -40 "$out/image-$which.log"; exit 1; }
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
  inside "$which" "version-$which" 'git --version; dpkg-query --show git || true'
  say "$which: $(tr '\n' ' ' < "$out/version-$which.log")"
done

inside own build "cargo build --locked $crates --examples --bins && cargo test --locked $crates --no-run" ||
  { tail -60 "$out/build.log"; say 'The build failed.'; exit 1; }

# The small ones first: without these the rest says nothing.
part() { # <which> <log> <what it is> <command>
  if inside "$1" "$2" "$4" && grep -q '^test result: ok\. [1-9]' "$out/$2.log"; then say "good  $3"
  else say "BAD   $3 ($2.log)"; bad=1; tail -40 "$out/$2.log"; fi
}
part own stays 'the Git of the distribution stays offline when asked' \
  'cargo test --locked -p git --lib run::tests && cargo test --locked -p git --test offline'
for which in half first; do
  part "$which" "refused-$which" "the Git without the whole update ($which) is refused, and says why" \
    'SAVRION_TEST_OLD_GIT=1 cargo test --locked -p git --lib run::tests'
done
part own marks 'the names at the marks of a clash' 'cargo test --locked -p git --lib oldmerge::'
part own between 'copying between two folders reads only the folder that was asked for (own)' 'cargo test --locked -p git --test between'
part new between-new 'copying between two folders reads only the folder that was asked for (new)' 'cargo test --locked -p git --test between'
for which in own new; do
  part "$which" "same-$which" "copies, merges, solving, branches and Undo ($which)" 'cargo test --locked -p git --test same'
done
if [ -s "$out/same-own.txt" ] && diff "$out/same-own.txt" "$out/same-new.txt" > "$out/same.diff"; then
  say "good  both Gits made the same bytes ($(wc -l < "$out/same-own.txt") lines compared)"
else
  say 'BAD   the Gits made other bytes (same.diff)'; bad=1; head -40 "$out/same.diff"
fi

# Everything, with both. One run after the other: some tests measure time.
for which in own new; do
  inside "$which" "all-$which" "cargo test --locked --no-fail-fast $crates" || true
  sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' "$out/all-$which.log" | sort -u > "$out/failed-$which.txt"
  say "$which: $(awk '/^test result:/ { good += $4; bad += $6 } END { print good + 0, "tests passed,", bad + 0, "failed" }' "$out/all-$which.log")"
  # A test program that stops halfway has no result, and no list of its failures.
  began=$(grep -cE '^ +(Running|Doc-tests) ' "$out/all-$which.log" || true)
  ended=$(grep -c '^test result:' "$out/all-$which.log" || true)
  if [ "$began" -le 3 ] || [ "$began" != "$ended" ]; then
    say "BAD   with $which $began test programs began and $ended ended"; bad=1
  fi
  failed=$(awk '/^test result:/ { n += $6 } END { print n + 0 }' "$out/all-$which.log")
  named=$(grep -c '^test .* \.\.\. FAILED$' "$out/all-$which.log" || true)
  [ "$failed" = "$named" ] || { say "BAD   $failed failed with $which, and $named of those have a name"; bad=1; }
done
comm -23 "$out/failed-own.txt" "$out/failed-new.txt" > "$out/only-own.txt"
if [ -s "$out/only-own.txt" ]; then
  say 'BAD   these fail only with the Git of the distribution:'; tee -a "$summary" < "$out/only-own.txt"; bad=1
else
  say 'good  no test fails only with the Git of the distribution'
fi
both=$(comm -12 "$out/failed-own.txt" "$out/failed-new.txt" | tr '\n' ' ')
[ -z "$both" ] || { say "BAD   these fail with both: $both"; bad=1; }

# The other way around: each repair taken out, and then its tests have to fail. Those that fail are counted by name.
why= # what the log then has to say
red() { # <which> <log> <what it is> <command> <test>...
  local which=$1 log=$2 what=$3 command=$4 name; shift 4
  inside "$which" "$log" "$command" || true
  grep -q "$why" "$out/$log.log" || { say "BAD   red for another reason: $what ($log.log)"; bad=1; }
  for name in "$@"; do
    if grep -qx "$name" "$out/failed-own.txt"; then say "BAD   it fails with the repair too, so this says nothing: $name"; bad=1
    elif grep -q "^test $name \.\.\. FAILED$" "$out/$log.log"; then say "good  red without it: $what: $name"
    else say "BAD   not red without it: $what: $name ($log.log)"; bad=1; fi
  done
}
without() { # <file> <sed command>
  sed -i "$2" "$1"
  if git diff --quiet -- "$1"; then say "BAD   $1 has another form now: change this script"; exit 1; fi
}
run=crates/git/src/run.rs lib=crates/git/src/lib.rs
offline='cargo test --locked --no-fail-fast -p git --test offline'
traps='a_missing_object_never_starts_the_program_of_a_remote a_missing_object_never_starts_a_helper nothing_is_fetched_from_a_remote_that_has_the_object'
without "$run" 's/if version < (2, 45, 1) {/if false \&\& version < (2, 45, 1) {/'
why='the program ran'
# shellcheck disable=SC2086 # a list of names
red first traps-first 'the question to Git, with the Git from before the update' "$offline" $traps
# The helper only starts when a branch opens, and with 2.45.0 the look for missing files stops that before.
# shellcheck disable=SC2086 # a list of names
red half traps-half 'the question to Git, with 2.45.0' "$offline" ${traps/a_missing_object_never_starts_a_helper/}
why=
git checkout -- "$run"

without "$run" 's/\["pack-objects", "--stdout", "-q"\]/["cat-file", "--batch-check"]/; s/^        0 => None,$/        0 => Some(true),/'
red half easy 'the question through a command that goes around the first form' \
  'SAVRION_TEST_OLD_GIT=1 cargo test --locked -p git --lib run::tests' run::tests::git_itself_is_asked_if_it_stays_offline
git checkout -- "$run"

between='cargo test --locked --no-fail-fast -p git --test between'
without "$run" 's/^    "fetch.bundleURI=",$/    "fetch.all=false",/'
red new bundle 'no list of bundles' "$between" a_list_of_bundles_isnt_read
git checkout -- "$run"
without "$lib" 's/let git = git.env("GIT_CONFIG_KEY_0", rule)/let git = git.env("GIT_CONFIG_KEY_0", "x.y")/; s/\.args(\["--upload-pack", "git-upload-pack"\])//; s/\.args(\[name.as_str(), what\])/.arg(from).args([what])/'
red own address 'the path under a name of its own' "$between" another_address_for_the_path_doesnt_count \
  a_rule_or_a_remote_for_exactly_this_path_doesnt_count
git checkout -- "$lib"

# Ubuntu 24.04's Git stops at a file that isn't downloaded, where others say "missing" and go on.
if [ "$image" = ubuntu:24.04 ]; then
  branches=crates/git/src/branches.rs
  without "$branches" 's/if away.is_none() \&\& code != 0 {/if false \&\& code != 0 {/'
  red own stops 'a Git that stops at the first missing file' 'cargo test --locked -p git --test branches' \
    a_branch_whose_files_arent_downloaded_waits_and_a_sparse_one_opens
  git checkout -- "$branches"
fi
exit "$bad"
