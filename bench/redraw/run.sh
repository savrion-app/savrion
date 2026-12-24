#!/usr/bin/env bash
# Old against new. bash bench/redraw/run.sh <old commit> <counts|same|times> [rounds]. Everything it makes goes to ./out.
# counts: which parts are drawn, with React's own timings, and where the time of code goes. same: nothing on the page is another than
# before. times: the page as people get it, old and new in turns, and the old one twice (`again`): that says how much chance does. ONLY="words;code" picks situations.
# The repository, Node and `npm ci` in ui are ready before this.
set -euo pipefail
cd "$(dirname "$0")/../.."
old=${1:?the old commit}; what=${2:?counts, same or times}; rounds=${3:-7}; O=out/redraw; bad=0; mkdir -p $O
git cat-file -e "$old^{commit}" 2>/dev/null || git fetch --unshallow origin || git fetch origin "$old"
[ -d $O/old ] || { mkdir -p $O/old; git archive "$old" | tar -x -C $O/old; node -e "require('fs').symlinkSync(require('path').resolve('ui/node_modules'), '$O/old/ui/node_modules', 'junction')"; }
build() { node bench/redraw/build.mjs $O/old/ui $O/old-$1 ${2:-}; node bench/redraw/build.mjs ui $O/new-$1 ${2:-}; }
case $what in
  counts) build count count; build page
    STILL=1 node bench/redraw/run.mjs $O/counts.json 1 old=$O/old-count new=$O/new-count 2>&1 | tee $O/counts.txt || bad=1
    for x in old new; do echo "== $x"; SAVRION_DEMO=$O/$x-page node bench/redraw/profile.mjs || bad=1; done 2>&1 | tee $O/profile.txt;;
  same) build page; node bench/redraw/same.mjs $O/old-page $O/new-page 2>&1 | tee $O/same.txt || bad=1;;
  times) build page; node bench/redraw/run.mjs $O/times.json "$rounds" old=$O/old-page new=$O/new-page again=$O/old-page 2>&1 | tee $O/times.txt || bad=1;;
esac
rm -rf $O/old $O/*-page $O/*-count
exit $bad
