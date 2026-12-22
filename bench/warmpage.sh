#!/usr/bin/env bash
# Only for a test branch, never to merge. Does Savrion open sooner when WebView2 keeps the prepared program of the page, and when the
# page isn't packed inside the program? Windows only, from the top of the repository: bash bench/warmpage.sh
# It changes files of the checkout. Results: out/. ROUNDS=20 is the number of starts that count, after three that don't.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo 'Only on a machine of GitHub.' >&2; exit 1; }
TOP=$(cygpath -m "$PWD"); OUT="$TOP/out"; BIN=$(cygpath -m "${RUNNER_TEMP:-$TOP/..}")/warmpage; mkdir -p "$OUT" "$BIN"
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$TOP/target"
python -m pip install --quiet --disable-pip-version-check psutil==7.0.0

# The same in every build: a name to recognise the page by, and the moment that the box can be typed in and was drawn.
cat >> ui/src/main.tsx <<'TS'

document.documentElement.dataset.warm = 'warmpage-one'
performance.mark('warm-script')
const warmLook = (): void => {
  const e = document.querySelector<HTMLTextAreaElement>('.start textarea')
  if (!e || document.activeElement !== e || !e.checkVisibility()) return void requestAnimationFrame(warmLook)
  const c = new MessageChannel(); c.port1.onmessage = () => { performance.mark('warm-box') }; c.port2.postMessage(0)
}
requestAnimationFrame(warmLook)
TS
page() { npm --prefix ui run build; }
build() { # <name> [--offline]
  # Tauri keeps packed files by the name of what is in them, also when packing is off by now.
  find target/release/build -maxdepth 3 -type d -name tauri-codegen-assets -exec rm -rf {} + 2>/dev/null || true
  touch apps/desktop/src/main.rs apps/desktop/build.rs
  cargo build --release "${2:---locked}" -j 4 -p engine -p savrion --bins
  mkdir -p "$BIN/$1"; cp target/release/savrion.exe target/release/savrion-engine.exe "$BIN/$1/"
}
npm --prefix ui ci --no-audit --no-fund
page; cp -r ui/dist "$BIN/page-one"
build new

# Another program of the page under the same names and with the same length: what an ordinary build never makes.
node - ui/dist <<'JS'
const fs = require('node:fs'), at = process.argv[2] + '/assets/'
const hit = fs.readdirSync(at).filter((f) => f.endsWith('.js') && fs.readFileSync(at + f, 'utf8').includes('warmpage-one'))
if (hit.length !== 1) throw new Error('warmpage-one is in ' + hit.length + ' files')
fs.writeFileSync(at + hit[0], fs.readFileSync(at + hit[0], 'utf8').replaceAll('warmpage-one', 'warmpage-two'))
JS
build same
# What an update brings: built again, so with other names.
sed -i "s/'warmpage-one'/'warmpage-two'/" ui/src/main.tsx; page; cp -r ui/dist "$BIN/page-two"; build two

# As it is now: without the arguments.
rm -rf ui/dist; cp -r "$BIN/page-one" ui/dist
sed -i '/\.additional_browser_args(/d' apps/desktop/src/main.rs apps/desktop/src/chats.rs
if grep -rn 'additional_browser_args' apps/desktop/src; then echo 'The old build still has the arguments' >&2; exit 1; fi
build old
# The same, with the page not packed.
sed -i 's/"compression", //' apps/desktop/Cargo.toml
if grep -n '"compression"' apps/desktop/Cargo.toml; then exit 1; fi
# Without packing the lock file has a few packages too many, so it may change here. Nothing new is fetched.
build plain --offline
git checkout -- apps/desktop/Cargo.toml Cargo.lock
{ (cd "$BIN" && sha256sum */savrion.exe && wc -c */savrion.exe)
  for n in old plain new; do echo "$n: the page can be read inside the program: $(grep -a -c warmpage-one "$BIN/$n/savrion.exe" || true)"; done
  diff <(ls "$BIN/page-one/assets") <(ls "$BIN/page-two/assets") || true; } 2>&1 | tee "$OUT/programs.txt"

# The setup program, with an empty file in place of the program for speech: only the difference counts. May fail, the rest goes on.
for n in old plain; do
  cp -r "$BIN/$n" "$BIN/setup-$n"; : > "$BIN/setup-$n/savrion-dictation.exe"
  if node packaging/build.mjs --with "$BIN/setup-$n" --try "$BIN/try-$n" > "$OUT/setup-$n.txt" 2>&1; then
    echo "setup without speech, $n: $(cat target/packaging/*-setup-try.exe | wc -c) bytes" | tee -a "$OUT/programs.txt"; rm -f target/packaging/*-setup-try.exe
  else echo "setup $n couldn't be made" | tee -a "$OUT/programs.txt"; fi
done
node bench/warmpage.mjs "$BIN" "$OUT" "${ROUNDS:-20}" 2>&1 | tee "$OUT/warmpage.txt"
