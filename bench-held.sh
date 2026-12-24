# bash bench-held.sh <commit without the repair> <times>
# The page gets no frame for a moment after you let go of a message, and while one is being sent, as on a full computer.
git fetch -q --depth=1 origin "$1" && git show "$1:ui/test/waiting.mjs" > ui/test/waiting-before.mjs || exit 1
cp ui/test/waiting.mjs ui/test/waiting-after.mjs
cat > held.py <<'PY'
import sys
for f in ('ui/test/waiting-before.mjs', 'ui/test/waiting-after.mjs'):
    s = open(f, encoding='utf8').read(); a = "await withEdge(async (p) => {\n"; assert s.count(a) == 1
    s = s.replace(a, a + """  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{
    let till = 0; const r = window.requestAnimationFrame.bind(window), go = (f) => { const ms = till - performance.now(); return ms > 0 ? setTimeout(go, ms, f) : r(f) }
    window.requestAnimationFrame = go; addEventListener('pointerup', () => { till = performance.now() + 700 }, true)
    window.heldReads = (l) => { till = performance.now() + 1900; return l() } }` })
"""); b = "savrionDemo.reads(${str(T)}, ${apart}, ${end})"; assert s.count(b) == 1
    s = s.replace(b, "heldReads(() => savrionDemo.reads(${str(T)}, ${apart}, ${end}))"); open(f, 'w', encoding='utf8').write(s)
PY
python held.py || exit 1
npm --prefix ui run demo >/dev/null || exit 1
for which in before after; do for part in 'Enter puts' 'of two that wait' 'with folded'; do red=0
  for ((i = 0; i < $2; i++)); do timeout 300 node "ui/test/waiting-$which.mjs" "$part" >one.txt 2>&1 || { red=$((red + 1)); [ $i = 0 ] && grep -A12 FAIL one.txt | cut -c1-300 | head -60; }; done
  echo "HELD $which the repair, '$part': $red of $2 red"; done; done
git checkout -q -- ui/test/waiting.mjs
for ((i = 0; i < 3; i++)); do node ui/test/waiting.mjs >one.txt 2>&1 && echo "whole test, nothing held: green" || { echo "whole test, nothing held: RED"; grep -A12 FAIL one.txt | cut -c1-300 | head -40; }; done
exit 0
