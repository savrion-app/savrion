# bash bench/drag/run.sh "<slower>:<busy programs>:<rounds> ..." <times the whole part of ui/test/waiting.mjs>
# Not under -e: every part has to run, also after a red one.
mkdir -p out; node --version; nproc
npm --prefix ui run demo >/dev/null || exit 1
for x in $1; do
  IFS=: read -r slow busy rounds <<<"$x"; pids=
  for ((i = 0; i < busy; i++)); do node -e 'for (;;) ;' & pids="$pids $!"; done
  [ -n "$HELD" ] && HOLD=500 BUSY=$busy timeout 600 node bench/drag/rounds.mjs "$slow" 5
  BUSY=$busy timeout 1800 node bench/drag/rounds.mjs "$slow" "$rounds" || echo "ROUNDS STOPPED ($x)"
  [ "$2" = 0 ] || for part in 'Enter puts' 'with folded'; do
    red=0; for ((i = 0; i < $2; i++)); do SLOW=$slow timeout 400 node ui/test/waiting.mjs "$part" >out/one.txt 2>&1 || { red=$((red + 1)); grep -v '^    at' out/one.txt | grep -A14 FAIL | cut -c1-500 | head -40; }; done
    echo "waiting.mjs '$part' at $x: $red of $2 red"
  done
  [ -n "$pids" ] && kill $pids
done
exit 0
