#!/usr/bin/env bash
# Old against new, in turns. bash bench/redraw/run.sh <old commit> [rounds] . Everything it makes goes to ./out.
# The repository, Node and `npm ci` in ui are ready before this.
set -euo pipefail
cd "$(dirname "$0")/../.."
old=${1:?the old commit}; rounds=${2:-7}; mkdir -p out/redraw; bad=0
[ -d out/redraw/old ] || { mkdir -p out/redraw/old; git archive "$old" | tar -x -C out/redraw/old; node -e "require('fs').symlinkSync(require('path').resolve('ui/node_modules'), 'out/redraw/old/ui/node_modules', 'junction')"; }
for x in old new; do ui=ui; [ $x = old ] && ui=out/redraw/old/ui
  node bench/redraw/build.mjs $ui out/redraw/$x-page; node bench/redraw/build.mjs $ui out/redraw/$x-count count
done
# Which parts are drawn: once for each, with React's own timings.
STILL=1 node bench/redraw/run.mjs out/redraw/counts.json 1 old=out/redraw/old-count new=out/redraw/new-count | tee out/redraw/counts.txt || bad=1
# Nothing on the page may be another than before.
node bench/redraw/same.mjs out/redraw/old-page out/redraw/new-page 2>&1 | tee out/redraw/same.txt || bad=1
# Time: the page as people get it.
node bench/redraw/run.mjs out/redraw/times.json "$rounds" old=out/redraw/old-page new=out/redraw/new-page | tee out/redraw/times.txt || bad=1
rm -rf out/redraw/old out/redraw/*-page out/redraw/*-count
exit $bad
