# bash bench/drag/repair.sh "<slower>:<rounds> ..."   Both versions on one machine: 8de447f2 as it is, and with the repair.
B=8de447f2f0840805f922a46cc885e9e6fa04f4cc; mkdir -p out; git fetch -q --depth=1 origin $B || exit 1; cp ui/src/queue.tsx after.tsx
for which in before after; do
  if [ $which = before ]; then git show $B:ui/src/queue.tsx > ui/src/queue.tsx; else cp after.tsx ui/src/queue.tsx; fi
  git diff --stat; npm --prefix ui run demo >/dev/null || exit 1
  for x in $1; do env LABEL="$which the repair," ${MODE:-REPAIR}=1 timeout 2400 node bench/drag/rounds.mjs "${x%%:*}" "${x##*:}" || echo "ROUNDS STOPPED $which $x"; done
done
